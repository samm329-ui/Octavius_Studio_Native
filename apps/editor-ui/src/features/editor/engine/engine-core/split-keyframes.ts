import type { KeyframeTrack } from "./types";
import { cubicSegmentControls, cubicProgressIntegral } from "../../curves/cubic-integral";

type Key = KeyframeTrack["keyframes"][number];
type Tracks = Record<string, KeyframeTrack>;

function mode(key: Key): string {
  return key.outgoingInterpolation ?? key.interpolation ?? "linear";
}

type Point = [number, number];

function splitCubic(out: Point, input: Point, u: number):
  { progress: number; leftOut: Point; leftIn: Point; rightOut: Point; rightIn: Point } | null {
  if (![...out, ...input].every(Number.isFinite) || out[0] < 0 || out[0] > 1 ||
      input[0] < 0 || input[0] > 1 || u <= 0 || u >= 1) return null;
  const mix = (a: Point, b: Point, t: number): Point =>
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
  const points = (t: number): [Point, Point, Point] => {
    const a = mix([0, 0], out, t), b = mix(out, input, t), c = mix(input, [1, 1], t);
    const d = mix(a, b, t), e = mix(b, c, t);
    return [a, d, e];
  };
  let lo = 0, hi = 1;
  for (let i = 0; i < 60; i++) {
    const t = (lo + hi) / 2;
    const [, d, e] = points(t);
    if (mix(d, e, t)[0] < u) lo = t; else hi = t;
  }
  const t = (lo + hi) / 2;
  const [a, d, e] = points(t);
  const c = mix(input, [1, 1], t), p = mix(d, e, t);
  if ([p[0], 1-p[0], p[1], 1-p[1]].some(n => Math.abs(n) < 1e-12)) return null;
  const left = (v: Point): Point => [v[0] / p[0], v[1] / p[1]];
  const right = (v: Point): Point => [(v[0]-p[0])/(1-p[0]), (v[1]-p[1])/(1-p[1])];
  return { progress: p[1], leftOut: left(a), leftIn: left(d), rightOut: right(e), rightIn: right(c) };
}

function speedDelta(keys: Key[], target: number): number {
  const speed = (k: Key) => k.value as number;
  let area = Math.min(target, keys[0].time) * speed(keys[0]) / 100;
  for (let i = 0; i + 1 < keys.length; i++) {
    const a = keys[i], b = keys[i + 1];
    const dt = Math.max(0, Math.min(target, b.time) - a.time);
    const v0 = speed(a), v1 = speed(b);
    const controls = cubicSegmentControls(a, b);
    if (mode(a) === "linear") area += dt * (v0 + v0 + (v1 - v0) * dt / (b.time - a.time)) / 200;
    else if (controls) {
      const span = b.time - a.time;
      area += (dt*v0 + span*(v1-v0)*cubicProgressIntegral(controls[0], controls[1], dt/span))/100;
    } else area += dt * v0 / 100;
  }
  const last = keys[keys.length - 1];
  return area + Math.max(0, target - last.time) * speed(last) / 100;
}

function boundaryId(key: Key, time: number, side: string): string {
  const bytes = new DataView(new ArrayBuffer(8));
  bytes.setFloat64(0, time, false);
  const bits = bytes.getBigUint64(0, false).toString(16).padStart(16, "0");
  return `split-${key.id}-${bits}-${side}`;
}

function constantBoundary(key: Key, time: number, side: string): Key {
  const { outgoingInterpolation: _outgoing, ...rest } = key;
  return { ...rest, id: boundaryId(key, time, side), time, interpolation: "hold" };
}

/** Plan all tracks before a split mutates the project. */
export function splitKeyframeTracks(
  tracks: Tracks | undefined, local: number, duration: number,
): { left: Tracks; right: Tracks; sourceDelta?: number } | null {
  const left: Tracks = {};
  const right: Tracks = {};
  let sourceDelta: number | undefined;
  for (const [property, track] of Object.entries(tracks ?? {})) {
    const keys = [...track.keyframes].sort((a, b) => a.time - b.time);
    if (keys.some((k, i) => !Number.isFinite(k.time) || (i > 0 && keys[i - 1].time === k.time))) return null;
    if (!keys.length) {
      left[property] = { ...track, keyframes: [] };
      right[property] = { ...track, keyframes: [] };
      continue;
    }
    if (property === "timeRemap") {
      if (keys.length < 2 || keys.some(k => k.time < 0 || typeof k.value !== "number" || !Number.isFinite(k.value) || k.value < 0))
        return null;
      for (let i = 0; i + 1 < keys.length; i++) {
        if (["linear", "hold", "step"].includes(mode(keys[i]))) continue;
        const controls = cubicSegmentControls(keys[i], keys[i+1]);
        if (!controls || controls.some(p => p[1] < 0 || p[1] > 1)) return null;
      }
      sourceDelta = speedDelta(keys, local);
    }
    let cubic: ReturnType<typeof splitCubic> = null;
    {
      const i = keys.findIndex((k, index) => index + 1 < keys.length && k.time < local && local < keys[index+1].time);
      if (i >= 0) {
        const controls = cubicSegmentControls(keys[i], keys[i+1]);
        if (controls) {
          cubic = splitCubic(controls[0], controls[1], (local-keys[i].time)/(keys[i+1].time-keys[i].time));
          if (!cubic) return null;
          keys[i] = { ...keys[i], interpolation: "bezier", outgoingInterpolation: "bezier", outHandle: cubic.leftOut };
          keys[i+1] = { ...keys[i+1], inHandle: cubic.rightIn };
        }
      }
    }
    const exact = keys.find(k => k.time === local);
    let boundary: Key;
    if (exact) {
      boundary = { ...exact };
    } else {
      const before = [...keys].reverse().find(k => k.time < local);
      const after = keys.find(k => k.time > local);
      if (before && after) {
        const interpolation = mode(before);
        if (cubic && typeof before.value === "number" && typeof after.value === "number") {
          boundary = { ...before, value: before.value + (after.value-before.value)*cubic.progress,
            inHandle: cubic.leftIn, outHandle: cubic.rightOut };
        } else if (interpolation === "hold" || interpolation === "step") boundary = { ...before };
        else if (interpolation === "linear" && typeof before.value === "number" && typeof after.value === "number") {
          const value = before.value + (after.value - before.value) * (local - before.time) / (after.time - before.time);
          boundary = { ...before, value };
        } else return null;
      } else if (before) boundary = { ...before };
      else if (after) boundary = { ...constantBoundary(after, local, "left"), id: after.id };
      else return null;
      boundary.id = boundaryId(boundary, local, "left");
    }
    boundary.time = local;
    const leftKeys = [...keys.filter(k => k.time < local), boundary];
    const rightKeys = [
      { ...boundary, id: boundaryId(boundary, local, "right"), time: 0 },
      ...keys.filter(k => k.time > local).map(k => ({ ...k, time: k.time - local })),
    ];
    if (property === "timeRemap") {
      if (leftKeys[0].time > 0) leftKeys.unshift(constantBoundary(leftKeys[0], 0, "start"));
      if (rightKeys.length === 1) rightKeys.push(constantBoundary(rightKeys[0], duration - local, "end"));
    }
    left[property] = { ...track, keyframes: leftKeys };
    right[property] = { ...track, keyframes: rightKeys };
  }
  return { left, right, sourceDelta };
}
