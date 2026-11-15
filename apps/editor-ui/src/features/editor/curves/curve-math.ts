/**
 * curve-math.ts — Bezier-string helpers + display-only sampling.
 *
 * - Bezier string round-trip (copy/paste in the curve tab)
 * - Velocity / acceleration sampling (derived analysis views; consumed by the
 *   SVG graph to draw the green/yellow curves)
 *
 * The easing formulas themselves live in the compiled Rust authority — never here.
 */

// ─── Bezier string helpers ──────────────────────────────────────────────────

export interface BezierParams {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

const BEZIER_RE =
  /cubic-bezier\s*\(\s*([+-]?\d*\.?\d+)\s*,\s*([+-]?\d*\.?\d+)\s*,\s*([+-]?\d*\.?\d+)\s*,\s*([+-]?\d*\.?\d+)\s*\)/i;

export function formatBezier(b: BezierParams): string {
  return `cubic-bezier(${b.x1.toFixed(3)}, ${b.y1.toFixed(3)}, ${b.x2.toFixed(3)}, ${b.y2.toFixed(3)})`;
}

/** Parse a cubic-bezier(...) string. Returns null on invalid input. */
export function parseBezier(s: string): BezierParams | null {
  const m = s.match(BEZIER_RE);
  if (!m) return null;
  const x1 = Number(m[1]);
  const y1 = Number(m[2]);
  const x2 = Number(m[3]);
  const y2 = Number(m[4]);
  if (![x1, y1, x2, y2].every(Number.isFinite)) return null;
  if (x1 < 0 || x1 > 1 || x2 < 0 || x2 > 1) return null;
  return { x1, y1, x2, y2 };
}

// ─── Velocity / acceleration — derived analysis views only ──────────────────
// Display helpers; the actual derivative math used elsewhere lives in wasm.
// velocityAt = first difference (h=1e-4), accelerationAt = second (h=1e-3).
export function velocityAt(f: (u: number) => number, u: number, h = 1e-4): number {
  const a = f(Math.max(0, u - h));
  const b = f(Math.min(1, u + h));
  if (!Number.isFinite(a) || !Number.isFinite(b)) return 0;
  return (b - a) / (2 * h);
}

export function accelerationAt(f: (u: number) => number, u: number, h = 1e-3): number {
  const a = f(Math.max(0, u - h));
  const b = f(Math.min(1, u + h));
  const c = f(u);
  if (!Number.isFinite(a) || !Number.isFinite(b) || !Number.isFinite(c)) return 0;
  return (b - 2 * c + a) / (h * h);
}
