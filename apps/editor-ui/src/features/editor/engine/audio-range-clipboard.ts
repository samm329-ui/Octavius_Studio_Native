/**
 * engine/audio-range-clipboard.ts — audio range clipboard + paste/loop.
 * The range clipboard is in-memory only (a duplicated range is anchored to a
 * source window, not to a file on disk).
 */

import {
  engineStore,
  nanoid,
  type Clip,
  type EditorCommand,
} from "./engine-core";
import {
  setPlayhead,
  setMarkIn,
  setMarkOut,
  clearMarks,
  setPlaying,
  addClip,
} from "./commands";
import { showEditorNotice } from "../editor-notice";
import { audioEditorStore } from "../panels/audio-workspace/audio-editor-store";
import { applyAtomicCommands } from "./atomic-commands";
import { getRangeContext } from "./audio-range-ops";

export interface AudioRangeClipboard {
  assetId?: string;
  name: string;
  trimFrom: number;
  trimTo: number;
  volumePct: number;
  details: Record<string, unknown>;
}

let rangeClipboard: AudioRangeClipboard | null = null;

export const hasRangeClipboard = (): boolean => rangeClipboard !== null;

export function copyRangeToClipboard(): boolean {
  const ctx = getRangeContext();
  if (!ctx) return false;
  const { clip } = ctx;
  const durationMs = ctx.endMs - ctx.startMs;
  rangeClipboard = {
    assetId: clip.assetId,
    name: `${clip.name} (range)`,
    trimFrom: clip.trim.from + ctx.startMs,
    trimTo: clip.trim.from + ctx.endMs,
    volumePct: Number(clip.details?.volume ?? 100) || 100,
    details: {
      ...(clip.details?.src ? { src: clip.details.src } : {}),
      ...(clip.details?.nativePath ? { nativePath: clip.details.nativePath } : {}),
      ...(clip.details?.audioSourceType
        ? { audioSourceType: clip.details.audioSourceType }
        : {}),
      ...(clip.metadata?.duration != null ? { duration: clip.metadata.duration } : {}),
      ...(clip.details?.duration != null ? { duration: clip.details.duration } : {}),
    },
  };
  showEditorNotice(`Copied ${(durationMs / 1000).toFixed(3)}s to clipboard`);
  return true;
}

/** Paste the copied range at the current playhead. */
export function pasteRangeAtPlayhead(): boolean {
  const clipboard = rangeClipboard;
  if (!clipboard) return false;
  const state = engineStore.getState() as any;
  const playhead = state.ui?.playheadTime ?? 0;
  const selection: string[] = state.ui?.selection ?? [];
  const sourceTrack =
    (selection.length > 0 && state.clips[selection[0]]?.trackId) ||
    Object.values(state.tracks as Record<string, any>).find((t: any) => t.group === "audio")?.id ||
    null;
  if (!sourceTrack) return false;
  const durationMs = Math.max(1, clipboard.trimTo - clipboard.trimFrom);
  const clip: Clip = {
    id: nanoid(),
    type: "audio",
    trackId: sourceTrack,
    assetId: clipboard.assetId,
    name: clipboard.name,
    display: { from: playhead, to: playhead + durationMs },
    trim: { from: clipboard.trimFrom, to: clipboard.trimTo },
    transform: {
      x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
      flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
    },
    details: {
      ...clipboard.details,
      volume: clipboard.volumePct,
      audioSourceType:
        (clipboard.details.audioSourceType as string | undefined) ?? "standalone",
    },
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
  applyAtomicCommands([addClip(clip, sourceTrack)], "Paste audio range");
  return true;
}

/** Loop the selected range for audition (sets Mark In/Out + plays). */
export function loopRange(): void {
  const ctx = getRangeContext();
  if (!ctx) return;
  const looping = audioEditorStore.getState().loopSelection;
  if (looping) {
    audioEditorStore.setLoopSelection(false);
    engineStore.dispatch(clearMarks());
    return;
  }
  audioEditorStore.setLoopSelection(true);
  engineStore.dispatch(setMarkIn(ctx.startAbs));
  engineStore.dispatch(setMarkOut(ctx.endAbs));
  engineStore.dispatch(setPlayhead(ctx.startAbs));
  engineStore.dispatch(setPlaying(true));
}
