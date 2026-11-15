/**
 * audio-range-overlay.tsx — visual range selection on the timeline.
 *
 * Subscribes ONLY to the audio editor store + clip geometry (not the whole
 * timeline), so dragging the selection re-renders a two-rect wash instead of
 * the track stack. Handles at both edges adjust the window; the duration is
 * drawn on a chip inside the wash.
 */

import React, { useCallback } from "react";
import { useEngineSelector } from "../engine";
import { selectAllClips } from "../engine/selectors";
import { useAudioEditor } from "../panels/audio-workspace/audio-editor-store";

interface AudioRangeOverlayProps {
  pixelsPerMs: number;
  trackPositions: Map<string, number>;
  trackInfoById: Map<string, { height: number }>;
}

export function AudioRangeOverlay({
  pixelsPerMs,
  trackPositions,
  trackInfoById,
}: AudioRangeOverlayProps) {
  const { state, store } = useAudioEditor();
  const clips = useEngineSelector(selectAllClips);
  const sel = state.rangeSelection;

  const adjustEdge = useCallback(
    (clipId: string, edge: "start" | "end") => (e: React.PointerEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const clip = clips.find((c) => c.id === clipId);
      if (!clip) return;
      const visible = Math.max(0, clip.display.to - clip.display.from);
      const clipLeftPx = clip.display.from * pixelsPerMs;
      // Convert back: pointer x in content space = handle clientX - container offset.
      // The overlay lives inside the same scrolled content box, so use movementX accumulate.
      let lastX = e.clientX;
      const onMove = (me: PointerEvent) => {
        const dx = (me.clientX - lastX) / pixelsPerMs;
        lastX = me.clientX;
        const current = store.getState().rangeSelection;
        if (!current || current.clipId !== clipId) return;
        let { startMs, endMs } = current;
        if (edge === "start") {
          startMs = Math.max(0, Math.min(endMs - 10, startMs + dx));
        } else {
          endMs = Math.min(visible, Math.max(startMs + 10, endMs + dx));
        }
        store.updateRangeSelection(clipId, startMs, endMs);
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove, true);
        window.removeEventListener("pointerup", onUp, true);
        window.removeEventListener("pointercancel", onUp, true);
      };
      window.addEventListener("pointermove", onMove, true);
      window.addEventListener("pointerup", onUp, true);
      window.addEventListener("pointercancel", onUp, true);
      void clipLeftPx;
    },
    [clips, pixelsPerMs, store],
  );

  if (!sel) return null;
  const clip = clips.find((c) => c.id === sel.clipId);
  if (!clip) return null;
  const top = trackPositions.get(clip.trackId);
  if (top === undefined) return null;
  const height = trackInfoById.get(clip.trackId)?.height ?? 36;

  const x = (clip.display.from + sel.startMs) * pixelsPerMs;
  const w = Math.max(2, (sel.endMs - sel.startMs) * pixelsPerMs);
  const secs = (sel.endMs - sel.startMs) / 1000;

  return (
    <div
      className="absolute z-[15] pointer-events-none"
      style={{ left: x, top, width: w, height }}
      data-audio-range={sel.clipId}
    >
      <div className="absolute inset-0 bg-[#A78BFA]/15 border-y border-[#A78BFA]/60" />
      <div className="absolute inset-0 border-x border-[#A78BFA]/80" />
      {/* Edge handles (interactive) */}
      <div
        className="absolute left-0 top-0 bottom-0 w-[6px] cursor-ew-resize pointer-events-auto bg-[#A78BFA]/70 hover:bg-[#C4B5FD]"
        onPointerDown={adjustEdge(sel.clipId, "start")}
        title="Drag to adjust selection start"
      />
      <div
        className="absolute right-0 top-0 bottom-0 w-[6px] cursor-ew-resize pointer-events-auto bg-[#A78BFA]/70 hover:bg-[#C4B5FD]"
        onPointerDown={adjustEdge(sel.clipId, "end")}
        title="Drag to adjust selection end"
      />
      {w > 88 && (
        <div className="absolute left-1/2 -translate-x-1/2 top-0.5 px-1 rounded bg-[#0B0B0E]/80 border border-[#A78BFA]/40 text-[8px] font-mono text-[#C4B5FD] whitespace-nowrap">
          {secs.toFixed(3)}s
        </div>
      )}
    </div>
  );
}
