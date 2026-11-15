/**
 * rotary-scale.ts — shared math + formatting for the rotary controls.
 * Value↔unit mapping (linear/log), arc geometry, clamp, formatters.
 */

export const SIZE_PX = {
  compact: 52,
  regular: 68,
  expanded: 88,
} as const;
export type RotarySize = keyof typeof SIZE_PX;
export type RotaryScaling = "linear" | "log";

export const START_DEG = -135;
export const END_DEG = 135;
export const SWEEP = END_DEG - START_DEG;

export const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** Default unit-aware formatter used by the readout and exact entry. */
export function defaultFormatValue(v: number, unit?: string): string {
  const abs = Math.abs(v);
  const digits = abs >= 100 ? 0 : abs >= 10 ? 1 : 2;
  const formatted = v.toFixed(digits);
  return unit ? `${formatted} ${unit}` : formatted;
}

/** Normalize a value to 0..1 in the control's scale. */
export function valueToUnit(v: number, min: number, max: number, scaling: RotaryScaling): number {
  if (scaling === "log") {
    const lo = Math.max(min, 1e-6);
    const hi = Math.max(max, lo * 1.001);
    const clamped = clamp(v, lo, hi);
    return Math.log(clamped / lo) / Math.log(hi / lo);
  }
  return (v - min) / (max - min);
}

export function unitToValue(u: number, min: number, max: number, scaling: RotaryScaling): number {
  const t = clamp(u, 0, 1);
  if (scaling === "log") {
    const lo = Math.max(min, 1e-6);
    const hi = Math.max(max, lo * 1.001);
    return lo * Math.pow(hi / lo, t);
  }
  return min + t * (max - min);
}

export function polar(cx: number, cy: number, r: number, deg: number) {
  const rad = ((deg - 90) * Math.PI) / 180;
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
}

export function arcPath(cx: number, cy: number, r: number, fromDeg: number, toDeg: number) {
  const start = polar(cx, cy, r, fromDeg);
  const end = polar(cx, cy, r, toDeg);
  const large = Math.abs(toDeg - fromDeg) > 180 ? 1 : 0;
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${large} 1 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}
