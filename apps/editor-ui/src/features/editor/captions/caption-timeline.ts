import { invokeNative } from "../bridge/native-invoke";

export interface CaptionWordTiming {
  word: string;
  startMs: number;
  endMs: number;
  isPower: boolean;
  isKeyword?: boolean;
  alignment?: string;
  timingConfidence?: number | null;
}

export interface CaptionLayerInput {
  startMs: number;
  endMs: number;
  words: ReadonlyArray<{
    text: string;
    startMs: number;
    endMs: number;
    bold?: boolean;
    alignment?: string;
    timingConfidence?: number | null;
  }>;
}

export interface CaptionClipSpec {
  id: string;
  from: number;
  to: number;
  text: string;
  words: CaptionWordTiming[];
}

export interface CaptionSourceMapping {
  trimFromMs: number;
  trimToMs?: number;
  speedFactor: number;
  reverse?: boolean;
}

export interface CaptionPlacement {
  timelineOffsetMs: number;
  sourceMapping: CaptionSourceMapping;
}

function speedFactorFromDetails(details: Record<string, unknown>): number {
  const timeRemap = details.timeRemap === undefined ? 100 : details.timeRemap;
  const playbackRate = details.playbackRate === undefined ? 1 : details.playbackRate;
  if (typeof timeRemap !== "number" || !Number.isFinite(timeRemap))
    throw new TypeError(`Invalid clip timeRemap for caption placement: ${String(timeRemap)}`);
  if (typeof playbackRate !== "number" || !Number.isFinite(playbackRate))
    throw new TypeError(`Invalid clip playbackRate for caption placement: ${String(playbackRate)}`);
  return Math.max(0.0625, (timeRemap / 100) * Math.max(0, playbackRate));
}

export function captionPlacementFromClip(clip: {
  display: { from: number; to: number };
  trim: { from: number; to: number };
  details: Record<string, unknown>;
}): CaptionPlacement {
  const { display, trim, details } = clip;
  if (!Number.isFinite(display.from) || !Number.isFinite(trim.from)) {
    throw new TypeError("Invalid clip timing for caption placement.");
  }
  return {
    timelineOffsetMs: display.from,
    sourceMapping: {
      trimFromMs: trim.from,
      ...(Number.isFinite(trim.to) && trim.to > trim.from ? { trimToMs: trim.to } : {}),
      speedFactor: speedFactorFromDetails(details),
      reverse: details.reverse === true,
    },
  };
}

export interface BuildCaptionClipsArgs {
  layers: ReadonlyArray<CaptionLayerInput>;
  wordsPerLine: number;
  timelineOffsetMs: number;
  sourceMapping?: CaptionSourceMapping;
}

export async function buildCaptionClips(args: BuildCaptionClipsArgs): Promise<CaptionClipSpec[]> {
  if (!Number.isFinite(args.timelineOffsetMs)) throw new TypeError("Invalid caption timeline offset");
  const pending = invokeNative<CaptionClipSpec[]>("octavius_caption_plan", { request: args });
  if (!pending) throw new Error("Native caption planning is unavailable");
  return pending;
}
