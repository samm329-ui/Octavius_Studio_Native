import { invokeNative } from "./native-invoke";
import type { EditorCommand } from "../engine/engine-core";
import type { RevisionFence } from "./native-content-driver";
import type { ImportedCue, ParsedCaptionFile } from "../captions/caption-file-import";

export async function parseCaptionFileNative(content: string): Promise<ParsedCaptionFile> {
  const pending = invokeNative<ParsedCaptionFile>("octavius_caption_file_parse", { content });
  if (!pending) throw new Error("Native caption parsing is unavailable.");
  const result = await pending;
  if (!result) throw new Error("Native caption parsing is unavailable.");
  return result;
}

export interface CaptionImportSpec {
  from: number;
  to: number;
  text: string;
  words: { word: string; start: number; end: number }[];
  wordTimingSource: "synthetic";
}

export interface NativeCaptionFilePlan {
  fence: RevisionFence;
  plan: { commands: EditorCommand[]; clipIds: string[]; specs: CaptionImportSpec[]; warnings: string[] };
}

export interface CaptionFilePlanRequest {
  cues: readonly ImportedCue[];
  offsetMs: number;
  trackId: string | null;
  sourceName: string;
  format: "srt" | "vtt";
  fontSize: number;
  fontFamily: string;
  fontUrl: string;
  scale: number;
}

export async function planCaptionFileNative(
  request: CaptionFilePlanRequest,
  invoke: typeof invokeNative = invokeNative,
): Promise<NativeCaptionFilePlan> {
  const pending = invoke<NativeCaptionFilePlan>("octavius_caption_file_plan", { request: {
    ...request,
    cues: request.cues.map(({ startMs, endMs, text, id, settings }) => ({
      startMs, endMs, text,
      ...(id !== undefined ? { id } : {}),
      ...(settings !== undefined ? { settings } : {}),
    })),
  } });
  if (!pending) throw new Error("Native caption planning is unavailable.");
  const result = await pending;
  if (!result) throw new Error("Native caption planning is unavailable.");
  return result;
}
