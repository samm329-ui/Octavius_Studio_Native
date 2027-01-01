import { invokeNative } from "../bridge/native-invoke";

export interface CaptionWordTiming {
  word: string;
  startMs: number;
  endMs: number;
  isPower: boolean;
  isKeyword?: boolean;
  alignment?: string;
  timingConfidence?: number | null;
  speaker?: number | null;
  speakerOverlap?: boolean;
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
    speaker?: number | null;
    speakerOverlap?: boolean;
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
  if (!Number.isFinite(display.from)) {
    throw new TypeError(`Invalid clip display.from for caption placement: ${String(display.from)}`);
  }
  if (!Number.isFinite(trim.from)) {
    throw new TypeError(`Invalid clip trim.from for caption placement: ${String(trim.from)}`);
  }
  const hasTrimEnd = Number.isFinite(trim.to) && trim.to > trim.from;
  return {
    timelineOffsetMs: display.from,
    sourceMapping: {
      trimFromMs: trim.from,
      ...(hasTrimEnd ? { trimToMs: trim.to } : {}),
      speedFactor: speedFactorFromDetails(details),
      reverse: details.reverse === true,
    },
  };
}

export interface BuildCaptionClipsArgs {
  layers: ReadonlyArray<CaptionLayerInput>;
  wordsPerLine: number;
  timelineOffsetMs: number;
  /** Source-media offset (ms) of an extraction that began at a source range. */
  sourceOffsetMs?: number;
  sourceMapping?: CaptionSourceMapping;
}

export async function buildCaptionClips(args: BuildCaptionClipsArgs): Promise<CaptionClipSpec[]> {
  if (!Number.isFinite(args.timelineOffsetMs)) throw new TypeError("Invalid caption timeline offset");
  const sourceOffsetMs = args.sourceOffsetMs ?? 0;
  if (!Number.isFinite(sourceOffsetMs)) {
    throw new TypeError(`Invalid caption source offset: ${String(sourceOffsetMs)}`);
  }
  const layers = sourceOffsetMs === 0
    ? args.layers
    : args.layers.map((layer) => ({
        ...layer,
        words: layer.words.map((word) => ({
          ...word,
          startMs: word.startMs + sourceOffsetMs,
          endMs: word.endMs + sourceOffsetMs,
        })),
      }));
  const { sourceOffsetMs: _applied, ...request } = args;
  const pending = invokeNative<CaptionClipSpec[]>("octavius_caption_plan", { request: { ...request, layers } });
  if (!pending) throw new Error("Native caption planning is unavailable");
  return pending;
}
