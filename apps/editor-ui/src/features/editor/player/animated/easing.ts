/**
 * Local easing helpers replacing the `remotion` `Easing` import.
 * Only `linear`, `ease`, and `elastic(bounciness)` are used by the editor's
 * animation presets and picker. Formulas match Remotion / React Native Easing.
 */

export type EasingFn = (t: number) => number;

function cubicBezier(x1: number, y1: number, x2: number, y2: number): EasingFn {
  return (t: number): number => {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    // Newton-Raphson solve for parameter u such that B_x(u) = t
    let u = t;
    for (let i = 0; i < 8; i++) {
      const inv = 1 - u;
      const bx = 3 * inv * inv * u * x1 + 3 * inv * u * u * x2 + u * u * u;
      const dx = 3 * inv * inv * x1 + 6 * inv * u * (x2 - x1) + 3 * u * u * (1 - x2);
      if (Math.abs(dx) < 1e-6) break;
      u -= (bx - t) / dx;
      if (u < 0) u = 0;
      else if (u > 1) u = 1;
    }
    const inv = 1 - u;
    return 3 * inv * inv * u * y1 + 3 * inv * u * u * y2 + u * u * u;
  };
}

export const Easing = {
  linear: (t: number): number => t,
  /** Matches Remotion/React Native `Easing.ease`: cubic-bezier(0.42, 0, 1, 1). */
  ease: cubicBezier(0.42, 0, 1, 1),
  /** Matches Remotion/React Native `Easing.elastic(bounciness)`. */
  elastic(bounciness = 1): EasingFn {
    const p = bounciness * Math.PI;
    return (t: number): number =>
      1 - Math.pow(Math.cos((t * Math.PI) / 2), 3) * Math.cos(t * p);
  },
} as const;
