type Point = [number, number];
type CurveKey = {
  interpolation: string;
  outgoingInterpolation?: string;
  outHandle?: Point;
  inHandle?: Point;
  handles?: { out: Point; in: Point };
  presetRef?: { id: string };
};

export function cubicSegmentControls(a: CurveKey, b: CurveKey): [Point, Point] | null {
  const mode = a.outgoingInterpolation ?? a.interpolation;
  let points: [Point, Point];
  switch (mode) {
    case "bezier": case "auto-bezier": case "continuous-bezier": case "auto": case "continuous":
      points = [a.outHandle ?? a.handles?.out ?? [0.42, 0], b.inHandle ?? b.handles?.in ?? [0.58, 1]];
      break;
    case "ease-in": points = [[0.42, 0], [1, 1]]; break;
    case "ease-out": points = [[0, 0], [0.58, 1]]; break;
    case "ease-in-out": case "ease": points = [[0.42, 0], [0.58, 1]]; break;
    case "preset":
      switch (a.presetRef?.id) {
        case "ease": points = [[0.25, 0.1], [0.25, 1]]; break;
        case "easeIn": case "ease-in": points = [[0.42, 0], [1, 1]]; break;
        case "easeOut": case "ease-out": points = [[0, 0], [0.58, 1]]; break;
        case "easeInOut": case "ease-in-out": points = [[0.42, 0], [0.58, 1]]; break;
        case "snappy": points = [[0.22, 1], [0.36, 1]]; break;
        default: return null;
      }
      break;
    default: return null;
  }
  return points.flat().every(Number.isFinite) && points[0][0] >= 0 && points[0][0] <= 1 &&
    points[1][0] >= 0 && points[1][0] <= 1 ? points : null;
}

/** Integral of normalized cubic progress over the time interval [0, u]. */
export function cubicProgressIntegral(out: Point, input: Point, u: number): number {
  u = Math.max(0, Math.min(1, u));
  const poly = (a: number, b: number): [number, number, number] => [3*a, 3*b-6*a, 1+3*a-3*b];
  const x = poly(out[0], input[0]), y = poly(out[1], input[1]);
  let lo = 0, hi = 1;
  for (let i = 0; i < 52; i++) {
    const t = (lo+hi)/2;
    if (((x[2]*t+x[1])*t+x[0])*t < u) lo = t; else hi = t;
  }
  const t = (lo+hi)/2;
  let area = 0;
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) {
    const power = i+j+2;
    area += y[i]*(j+1)*x[j]*Math.pow(t, power)/power;
  }
  return area;
}
