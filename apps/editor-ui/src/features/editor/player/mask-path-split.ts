import type { MaskPoint } from "../engine/engine-core";

type Point = { x: number; y: number };
const mix = (a: Point, b: Point, t: number): Point => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

function split(a: MaskPoint, b: MaskPoint, t: number) {
  const p = mix(a, a.handleOut ?? a, t), q = mix(a.handleOut ?? a, b.handleIn ?? b, t);
  const r = mix(b.handleIn ?? b, b, t), s = mix(p, q, t), u = mix(q, r, t);
  return { p, r, s, u, at: mix(s, u, t) };
}

/** Insert on the nearest closed-path segment. De Casteljau preserves the curve. */
export function insertMaskPoint(points: MaskPoint[], pointer: Point, id: string, tolerance: number): MaskPoint[] | null {
  if (points.length < 3 || tolerance <= 0) return null;
  let best = { index: -1, t: 0, distance: Infinity };
  for (let index = 0; index < points.length; index++) {
    const a = points[index], b = points[(index + 1) % points.length];
    const curved = !!(a.handleOut || b.handleIn);
    const at = (t: number) => curved ? split(a, b, t).at : mix(a, b, t);
    let sample = 0, d = Infinity;
    for (let i = 0; i <= 32; i++) {
      const next = distance(at(i / 32), pointer);
      if (next < d) { d = next; sample = i; }
    }
    let lo = Math.max(0, (sample - 1) / 32), hi = Math.min(1, (sample + 1) / 32);
    for (let i = 0; i < 20; i++) {
      const l = lo + (hi - lo) / 3, r = hi - (hi - lo) / 3;
      if (distance(at(l), pointer) < distance(at(r), pointer)) hi = r; else lo = l;
    }
    const t = (lo + hi) / 2, dist = distance(at(t), pointer);
    if (dist < best.distance) best = { index, t, distance: dist };
  }
  if (best.distance > tolerance || best.t < 0.01 || best.t > 0.99) return null;
  const next = points.map(p => ({ ...p }));
  const a = next[best.index], b = next[(best.index + 1) % next.length];
  let inserted: MaskPoint;
  if (a.handleOut || b.handleIn) {
    const cut = split(a, b, best.t);
    a.handleOut = cut.p; b.handleIn = cut.r;
    inserted = { id, ...cut.at, handleIn: cut.s, handleOut: cut.u };
  } else inserted = { id, ...mix(a, b, best.t) };
  next.splice(best.index + 1, 0, inserted);
  return next;
}
