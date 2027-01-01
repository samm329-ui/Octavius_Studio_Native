import type { Clip } from "./engine-core";

/** Static source rate for display and pointer coordinates. */
export function clipSourceRate(clip: Clip): number {
  const d = clip.details ?? {};
  const tr = typeof d.timeRemap === "number" ? d.timeRemap : 100;
  const pr = typeof d.playbackRate === "number" ? d.playbackRate : 1;
  return Math.max(0.0625, (tr / 100) * Math.max(0, pr));
}

/** F-01: reverse playback flag, same predicate as evaluation. */
export function clipIsReversed(clip: Clip): boolean {
  return (clip.details as Record<string, unknown> | undefined)?.reverse === true
    && clip.trim.to > clip.trim.from;
}

