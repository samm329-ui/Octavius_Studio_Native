/**
 * audio-range-gesture.ts — time-range selection gestures for the Audio
 * Workspace's clip waveform surface.
 *
 * Semantics (Audacity-style):
 *   - press on a clip body and drag → a clip-local time selection
 *   - press without dragging         → clear the range, seek the playhead,
 *                                      keep the clip selected
 *   - shift+press                    → extend/shrink the existing range by
 *                                      the nearest edge (or start one from
 *                                      the current selection)
 *   - double-click                   → select the entire visible clip
 *
 * The gesture never moves clips; clip dragging lives on the Move tool.
 */

import React, { useCallback } from "react";
import { engineStore, type EditorCommand } from "../engine/engine-core";
import { setPlayhead, setSelection } from "../engine/commands";
import { audioEditorStore } from "../panels/audio-workspace/audio-editor-store";

const MIN_DRAG_MS = 40;
const SNAP_PX = 6;

interface AudioRangeGestureParams {
  pixelsPerMs: number;
  dispatch: (cmd: EditorCommand) => void;
}

export function useAudioRangeGesture({ pixelsPerMs, dispatch }: AudioRangeGestureParams) {
  const beginRangeDrag = useCallback(
    (e: React.MouseEvent, clipId: string) => {
      const state = engineStore.getState();
      const clip = state.clips[clipId];
      if (!clip) return;
      e.preventDefault();
      e.stopPropagation();

      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      const visible = Math.max(0, (clip.display?.to ?? 0) - (clip.display?.from ?? 0));
      const localAt = (clientX: number): number =>
        Math.max(0, Math.min(visible, (clientX - rect.left) / pixelsPerMs));

      const snapLocal = (v: number): number => {
        if (!audioEditorStore.getState().snapEnabled) return v;
        const threshold = SNAP_PX / pixelsPerMs;
        const candidates: number[] = [0, visible];
        const ui = engineStore.getState().ui;
        const base = clip.display.from;
        const playheadMs = ui?.playheadTime;
        if (typeof playheadMs === "number") candidates.push(playheadMs - base);
        if (typeof ui?.markIn === "number") candidates.push(ui.markIn - base);
        if (typeof ui?.markOut === "number") candidates.push(ui.markOut - base);
        candidates.push(Math.round(v / 10) * 10);
        for (const c of candidates) {
          if (c >= 0 && c <= visible && Math.abs(c - v) <= threshold) return c;
        }
        return v;
      };

      const anchor = snapLocal(localAt(e.clientX));
      const existing = audioEditorStore.getState().rangeSelection;
      const extending =
        e.shiftKey && existing && existing.clipId === clipId;

      // During shift-extension the "anchor" is the existing edge farthest
      // from the grab point; the dragged edge follows the cursor.
      let fixedEdge = anchor;
      if (extending && existing) {
        const s = existing.startMs;
        const en = existing.endMs;
        fixedEdge = anchor - s < en - anchor ? en : s;
      }

      let dragged = extending && existing ? { startMs: fixedEdge, endMs: anchor } : { startMs: anchor, endMs: anchor };
      const paint = () => {
        audioEditorStore.updateRangeSelection(
          clipId,
          Math.min(dragged.startMs, dragged.endMs),
          Math.max(dragged.startMs, dragged.endMs),
        );
      };
      paint();

      let moved = false;
      const onMove = (me: MouseEvent) => {
        const v = snapLocal(localAt(me.clientX));
        dragged = { startMs: fixedEdge, endMs: v };
        if (Math.abs(dragged.startMs - dragged.endMs) >= MIN_DRAG_MS) moved = true;
        paint();
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove, true);
        window.removeEventListener("pointerup", onUp, true);
        window.removeEventListener("pointercancel", onUp, true);
        if (!moved) {
          audioEditorStore.clearSelection();
          dispatch(setSelection([clipId]));
          dispatch(setPlayhead(Math.max(0, clip.display.from + anchor)));
          return;
        }
        paint();
        dispatch(setSelection([clipId]));
      };
      window.addEventListener("pointermove", onMove, true);
      window.addEventListener("pointerup", onUp, true);
      window.addEventListener("pointercancel", onUp, true);
    },
    [pixelsPerMs, dispatch],
  );

  const selectEntireClip = useCallback(
    (clipId: string) => {
      const state = engineStore.getState();
      const clip = state.clips[clipId];
      if (!clip) return;
      const visible = Math.max(0, (clip.display?.to ?? 0) - (clip.display?.from ?? 0));
      audioEditorStore.updateRangeSelection(clipId, 0, visible);
      dispatch(setSelection([clipId]));
    },
    [dispatch],
  );

  return { beginRangeDrag, selectEntireClip };
}
