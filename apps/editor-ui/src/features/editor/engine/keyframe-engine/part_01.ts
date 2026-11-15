// Part 1 of the split module.
//
// NOTE (2026-11-13): this file used to treat formulas as frozen copies of the
// browser library ("mechanically split, logic unchanged"). Preset evaluation is
// now a DELEGATION to the compiled Rust authority (via `curves/easing-wasm.ts`)
// (Rust authority: `ner_curves::easing::evaluate_preset`, locked via
// `rust/export/tests/fixtures/easing-golden.json`). Storage semantics are
// unchanged; the easing formulas are shared, not duplicated.
import { evaluatePreset } from "../../curves/easing-wasm";
import { solveCubicBezier } from "../../curves/bezier-core";

/**
 * Keyframe Engine
 * Handles keyframe storage, interpolation (Linear, Bezier, Hold), and value sampling.
 * This is the core animation math — all effect parameters animate through this.
 *
 * Canonical semantics (see Issues/keyframe_system_implementation.md):
 *  - Times are clip-local milliseconds.
 *  - Segment A→B uses A's OUTGOING interpolation (`outgoingInterpolation`
 *    falling back to the legacy `interpolation` field).
 *  - Boolean / enum / discrete values never numerically interpolate (hold).
 *  - Colors interpolate per RGB channel with the segment's eased progress.
 *  - Interpolation/progress math is delegated to the compiled Rust authority;
 *    storage semantics here did not change. Performance work only removed
 *    redundant sorting/scanning (binary search + cached stitch paths).
 */

export type InterpolationType = "linear" | "bezier" | "hold" | "ease-in" | "ease-out" | "ease-in-out" | "preset";

export interface EasingPresetRef {
  id: string;
  params?: Record<string, number>;
}

/** Typed keyframe values. Numeric tracks stay `number`; colors are #rrggbb strings. */
export type KeyValue = number | string | boolean;

export type KeyValueTypeName = "number" | "color" | "boolean" | "enum";

export interface KeyframeHandle {
  /** Control handle for bezier, as [dx, dy] offset from keyframe */
  in: [number, number];
  out: [number, number];
}

export interface Keyframe {
  id: string;
  /** Time in milliseconds from clip start */
  time: number;
  value: KeyValue;
  /**
   * Legacy single-sided interpolation. Treated as this keyframe's OUTGOING
   * interpolation when `outgoingInterpolation` is absent (backward compat).
   */
  interpolation: InterpolationType;
  /** Used for bezier curves */
  handles?: KeyframeHandle;
  /** Explicit incoming interpolation (segment ENDING at this keyframe). */
  incomingInterpolation?: InterpolationType;
  /** Explicit outgoing interpolation (segment STARTING at this keyframe). Takes precedence over `interpolation`. */
  outgoingInterpolation?: InterpolationType;
  /** Outgoing bezier handle [dx, dy] for the segment starting here. */
  outHandle?: [number, number];
  /** Incoming bezier handle [dx, dy] for the segment ending here. */
  inHandle?: [number, number];
  /** Preset-based easing for the segment starting here (when interpolation === "preset"). */
  presetRef?: EasingPresetRef;
  /** Provenance of the keyframe: "tracking" (auto-generated) or "user" (manually authored). */
  source?: "tracking" | "user";
}

export interface KeyframeTrack {
  property: string;
  keyframes: Keyframe[];
  /** Default value when no keyframes exist */
  defaultValue: number;
  /**
   * Value domain of this track. When omitted, inferred from keyframe values:
   * all numbers → "number", all booleans → "boolean", etc.
   * Discrete domains ("boolean", "enum") always evaluate with hold semantics.
   */
  valueTypeName?: KeyValueTypeName;
}

// ─── Value-Type Helpers ───────────────────────────────────────────────────────

export function inferValueTypeName(track: KeyframeTrack): KeyValueTypeName {
  if (track.valueTypeName) return track.valueTypeName;
  const kfs = track.keyframes;
  if (kfs.length > 0) {
    const first = kfs[0].value;
    if (typeof first === "boolean") return "boolean";
    if (typeof first === "string") return /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(first) ? "color" : "enum";
  }
  return "number";
}

export function isDiscrete(typeName: KeyValueTypeName): boolean {
  return typeName === "boolean" || typeName === "enum";
}

/** Parse "#rrggbb" or "#rgb" into [r,g,b]. Returns null on failure. */
export function parseHexColor(value: string): [number, number, number] | null {
  let hex = value.slice(1);
  if (hex.length === 3) hex = hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2];
  if (hex.length !== 6) return null;
  const r = parseInt(hex.slice(0, 2), 16);
  const g = parseInt(hex.slice(2, 4), 16);
  const b = parseInt(hex.slice(4, 6), 16);
  if ([r, g, b].some((c) => Number.isNaN(c))) return null;
  return [r, g, b];
}

export function toHexChannel(v: number): string {
  const clamped = Math.max(0, Math.min(255, Math.round(v)));
  return clamped.toString(16).padStart(2, "0");
}

// ─── Interpolation Math ───────────────────────────────────────────────────────

/** Linear interpolation: constant rate of change */
export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

/**
 * Evaluate a cubic-bezier curve at parameter t (0–1).
 * Points: P0=0, P1=cx1, P2=cx2, P3=1 (normalized x-axis)
 * Returns the y value (the property value).
 *
 * Delegates to the parity-locked twin of `ner_curves::curves::solve_cubic_bezier`
 * (linear shortcut + Newton + bisection fallback) — one solver per side of the
 * language boundary, same math both ways.
 */
export function cubicBezier(t: number, p1x: number, p1y: number, p2x: number, p2y: number): number {
  return solveCubicBezier(p1x, p1y, p2x, p2y, t);
}

/** Standard CSS-style easing presets */
export const EASE_PRESETS: Record<string, [number, number, number, number]> = {
  "ease-in": [0.42, 0, 1, 1],
  "ease-out": [0, 0, 0.58, 1],
  "ease-in-out": [0.42, 0, 0.58, 1],
  "linear": [0, 0, 1, 1],
};

// ─── Preset Evaluation (single source — hard rule §1.15) ────────────────────
// Delegates to `curves/easing-wasm.ts`, the compiled Rust authority:
// authority `ner_curves::easing::evaluate_preset`. The twin is parity-locked
// against `rust/export/tests/fixtures/easing-golden.json` (≤ 1e-6) by
// `tests/easing-parity.test.ts`. Do NOT add formulas here.

export function clamp01Preset(v: number): number {
  return Math.max(0, Math.min(1, v));
}

export function evaluatePresetProgress(
  presetId: string,
  params: Record<string, number> | undefined,
  u: number,
): number {
  return evaluatePreset(presetId, params, clamp01Preset(u));
}

/**
 * Eased progress of segment k0→k1 at local time u ∈ [0,1].
 * For "hold" the caller holds at k0.value — this returns 0 as a sentinel
 * that the caller checks before interpolating.
 * This is the single segment-progress entry point (hard rule §1.15).
 */
export function segmentProgress(k0: Keyframe, k1: Keyframe, u: number): number {
  const mode = segmentInterpolation(k0);
  switch (mode) {
    case "hold":
      return 0;
    case "bezier": {
      const outH = resolveOutgoingHandle(k0);
      const inH = resolveIncomingHandle(k1);
      return cubicBezier(u, outH[0], outH[1], inH[0], inH[1]);
    }
    case "preset": {
      const ref = k0.presetRef;
      if (!ref) return u;
      return evaluatePresetProgress(ref.id, ref.params, u);
    }
    case "ease-in":
      return cubicBezier(u, 0.42, 0, 1, 1);
    case "ease-out":
      return cubicBezier(u, 0, 0, 0.58, 1);
    case "ease-in-out":
      return cubicBezier(u, 0.42, 0, 0.58, 1);
    default:
      return u; // linear
  }
}

// ─── Main Sampling Function ───────────────────────────────────────────────────

/** True when already ordered by time — lets us skip the defensive sort-copy. */
export function isSorted(keyframes: Keyframe[]): boolean {
  for (let i = 1; i < keyframes.length; i++) {
    if (keyframes[i].time < keyframes[i - 1].time) return false;
  }
  return true;
}

export function ensureSorted(keyframes: Keyframe[]): Keyframe[] {
  return isSorted(keyframes) ? keyframes : [...keyframes].sort((a, b) => a.time - b.time);
}

/**
 * Resolve the outgoing bezier handle of the LEFT segment keyframe.
 * Single source for the "outHandle ?? handles.out ?? default" rule.
 */
export function resolveOutgoingHandle(k0: Keyframe): [number, number] {
  return k0.outHandle ?? k0.handles?.out ?? [0.42, 0];
}

/**
 * Resolve the incoming bezier handle of the RIGHT segment keyframe.
 * (Fixed 2026-11-13: previously read k0.handles?.in — the LEGACY handles of
 * the left keyframe — instead of k1's.)
 */
export function resolveIncomingHandle(k1: Keyframe): [number, number] {
  return k1.inHandle ?? k1.handles?.in ?? [0.58, 1];
}

/**
 * Resolve the interpolation that governs segment k0→k1.
 * Per-segment semantics: the LEFT keyframe's outgoing mode wins.
 */
export function segmentInterpolation(k0: Keyframe): InterpolationType {
  return k0.outgoingInterpolation ?? k0.interpolation;
}

/**
 * Given a list of keyframes and a time (ms), return the interpolated value.
 * This is what the renderer calls every frame.
 *
 * Performance notes:
 *  - Tracks are stored sorted by mutation functions; sampling sorts only if
 *    an out-of-order array is detected (no per-frame O(n log n) copy).
 *  - The active segment is found via binary search instead of a full scan.
 */
export function sampleKeyValue(track: KeyframeTrack, timeMs: number): KeyValue {
  const { keyframes } = track;

  if (!keyframes || keyframes.length === 0) return track.defaultValue;
  const sorted = ensureSorted(keyframes);
  if (sorted.length === 1) return sorted[0].value;

  const typeName = inferValueTypeName(track);
  const discrete = isDiscrete(typeName);

  // Before first / after last: hold edge values
  if (timeMs <= sorted[0].time) return sorted[0].value;
  if (timeMs >= sorted[sorted.length - 1].time) return sorted[sorted.length - 1].value;

  // Binary search: find i such that sorted[i].time <= timeMs < sorted[i+1].time
  let lo = 0;
  let hi = sorted.length - 2;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (sorted[mid].time <= timeMs) lo = mid;
    else hi = mid - 1;
  }
  const k0 = sorted[lo];
  const k1 = sorted[lo + 1];

  // Exact keyframe hit: deterministic "last keyframe at this timestamp wins".
  // (Duplicate timestamps are prevented by addKeyframe's replace rule; this
  // guards hand-authored tracks.)
  if (timeMs === k0.time) return k0.value;

  const segmentDuration = k1.time - k0.time;
  if (segmentDuration === 0) return k0.value;

  // Discrete domains never interpolate regardless of declared mode
  if (discrete || segmentInterpolation(k0) === "hold") {
    return k0.value;
  }

  const t = (timeMs - k0.time) / segmentDuration; // normalized 0–1
  const yRaw = segmentProgress(k0, k1, t);
  const y = Number.isFinite(yRaw) ? yRaw : t;

  if (typeName === "color") {
    const c0 = parseHexColor(String(k0.value));
    const c1 = parseHexColor(String(k1.value));
    if (c0 && c1) {
      const r = Math.round(c0[0] + (c1[0] - c0[0]) * y);
      const g = Math.round(c0[1] + (c1[1] - c0[1]) * y);
      const b = Math.round(c0[2] + (c1[2] - c0[2]) * y);
      return `#${toHexChannel(r)}${toHexChannel(g)}${toHexChannel(b)}`;
    }
    // Unparseable color strings degrade to hold (never numerically mangled)
    return k0.value;
  }

  const v0 = typeof k0.value === "number" ? k0.value : Number(k0.value) || 0;
  const v1 = typeof k1.value === "number" ? k1.value : Number(k1.value) || 0;
  return v0 + (v1 - v0) * y;
}

/**
 * Numeric scalar sampling. Backward-compatible wrapper over sampleKeyValue —
 * all pre-existing callers (transform, crop, audio, time remap) use this.
 */
export function sampleKeyframeTrack(track: KeyframeTrack, timeMs: number): number {
  const value = sampleKeyValue(track, timeMs);
  if (typeof value === "number") return value;
  const n = Number(value);
  return Number.isFinite(n) ? n : track.defaultValue;
}

// ─── Keyframe Mutations ───────────────────────────────────────────────────────

export function addKeyframe(track: KeyframeTrack, kf: Omit<Keyframe, "id">): KeyframeTrack {
  const id = crypto.randomUUID();
  const newKf: Keyframe = { id, ...kf };
  const existing = track.keyframes.findIndex((k) => k.time === kf.time);
  if (existing !== -1) {
    // Replace at same time
    const updated = [...track.keyframes];
    updated[existing] = newKf;
    return { ...track, keyframes: updated };
  }
  return {
    ...track,
    keyframes: [...track.keyframes, newKf].sort((a, b) => a.time - b.time),
  };
}

export function removeKeyframe(track: KeyframeTrack, id: string): KeyframeTrack {
  return { ...track, keyframes: track.keyframes.filter((k) => k.id !== id) };
}

export function moveKeyframe(track: KeyframeTrack, id: string, newTime: number): KeyframeTrack {
  return {
    ...track,
    keyframes: track.keyframes
      .map((k) => (k.id === id ? { ...k, time: newTime } : k))
      .sort((a, b) => a.time - b.time),
  };
}

export function updateKeyframeValue(track: KeyframeTrack, id: string, value: KeyValue): KeyframeTrack {
  return {
    ...track,
    keyframes: track.keyframes.map((k) => (k.id === id ? { ...k, value } : k)),
  };
}

export function updateKeyframeInterpolation(
  track: KeyframeTrack,
  id: string,
  interpolation: InterpolationType
): KeyframeTrack {
  return {
    ...track,
    keyframes: track.keyframes.map((k) => (k.id === id ? { ...k, interpolation } : k)),
  };
}

/** Which side of a keyframe a handle edit targets. */
export type HandleSide = "in" | "out";

/**
 * Set one bezier handle of a keyframe (spec §Phase 7 — editable handles).
 *
 * Writing a handle also promotes that SEGMENT to explicit per-segment bezier
 * ("outgoingInterpolation"/"incomingInterpolation") without destroying the
 * legacy single-sided `interpolation` field — the evaluator gives the
 * explicit fields precedence, so old data keeps evaluating identically until
 * the user actually touches a handle.
 */
export function updateKeyframeHandle(
  track: KeyframeTrack,
  id: string,
  side: HandleSide,
  dx: number,
  dy: number
): KeyframeTrack {
  const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
  const x = clamp01(dx);
  return {
    ...track,
    keyframes: track.keyframes.map((k) => {
      if (k.id !== id) return k;
      if (side === "out") {
        return {
          ...k,
          outHandle: [x, dy],
          outgoingInterpolation: "bezier",
        };
      }
      return {
        ...k,
        inHandle: [x, dy],
        incomingInterpolation: "bezier",
      };
    }),
  };
}
