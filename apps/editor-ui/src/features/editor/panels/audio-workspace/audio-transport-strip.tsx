"use client";

/**
 * audio-transport-strip.tsx — global transport + editing toolbar for the
 * Audio Editing Workspace.
 *
 * Timecode, play/stop, loop, snap, zoom and go-to-start. Everything routes
 * through the same engine commands the main transport uses — no parallel
 * transport authority.
 */

import React from "react";
import {
  Play,
  Pause,
  Square,
  SkipBack,
  Repeat,
  ZoomIn,
  ZoomOut,
  Maximize2,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { useEngineDispatch, useEngineSelector, useEnginePlayhead, useEngineDuration } from "../../engine";
import { setPlaying, setPlayhead, setZoom } from "../../engine/commands";
import { selectFps, selectZoom } from "../../engine/selectors";
import { fitZoom, ZOOM_MIN, ZOOM_MAX, zoomToPixelsPerMs } from "../../engine/time-scale";
import { useAudioEditor } from "./audio-editor-store";

/** Frame-accurate timecode: HH:MM:SS:FF. */
const fmtTimecode = (ms: number, fps: number): string => {
  if (!Number.isFinite(ms) || ms < 0) ms = 0;
  const safeFps = Math.max(1, Math.round(fps));
  const totalFrames = Math.floor((ms / 1000) * safeFps);
  const ff = totalFrames % safeFps;
  const totalSeconds = Math.floor(totalFrames / safeFps);
  const ss = totalSeconds % 60;
  const mm = Math.floor(totalSeconds / 60) % 60;
  const hh = Math.floor(totalSeconds / 3600);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(hh)}:${pad(mm)}:${pad(ss)}:${pad(ff)}`;
};

const SAMPLE_RATE = 48000;

export function AudioTransportStrip() {
  const dispatch = useEngineDispatch();
  const playhead = useEnginePlayhead();
  const duration = useEngineDuration();
  const fps = useEngineSelector(selectFps) || 30;
  const zoom = useEngineSelector(selectZoom);
  const isPlaying = useEngineSelector((s: any) => s.ui?.isPlaying ?? false);
  const { state: audioState, store: audioStore } = useAudioEditor();
  const pixelsPerMs = zoomToPixelsPerMs(zoom);

  const zoomPct = Math.round((Math.log(zoom / ZOOM_MIN) / Math.log(ZOOM_MAX / ZOOM_MIN)) * 100);
  const setZoomPct = (pct: number) => {
    const clamped = Math.max(0, Math.min(100, pct));
    dispatch(setZoom(ZOOM_MIN * Math.pow(ZOOM_MAX / ZOOM_MIN, clamped / 100)));
  };

  return (
    <div className="h-11 flex-none flex items-center gap-2 px-2 border-b border-border/40 bg-[#101218] select-none">
      {/* Transport cluster */}
      <div className="flex items-center gap-0.5 flex-none">
        <button
          type="button"
          title="Go to start"
          onClick={() => dispatch(setPlayhead(0))}
          className="w-7 h-7 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
        >
          <SkipBack className="w-3.5 h-3.5" fill="currentColor" />
        </button>
        <button
          type="button"
          title={isPlaying ? "Pause" : "Play"}
          onClick={() => dispatch(setPlaying(!isPlaying))}
          className="w-8 h-8 rounded-full flex items-center justify-center bg-[#A78BFA] text-[#0B0B0E] hover:bg-[#C4B5FD] transition-colors"
        >
          {isPlaying ? <Pause className="w-4 h-4" fill="currentColor" /> : <Play className="w-4 h-4 ml-0.5" fill="currentColor" />}
        </button>
        <button
          type="button"
          title="Stop (pause + return to zero)"
          onClick={() => {
            dispatch(setPlaying(false));
            dispatch(setPlayhead(0));
          }}
          className="w-7 h-7 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
        >
          <Square className="w-3.5 h-3.5" fill="currentColor" />
        </button>
      </div>

      {/* Timecode */}
      <button
        type="button"
        title="Playhead position"
        className="flex-none flex flex-col items-center justify-center px-2 h-8 rounded bg-[#08090C] border border-white/8 min-w-[118px]"
      >
        <span className="text-[13px] font-mono font-semibold text-[#E9E9EE] leading-none" style={{ fontVariantNumeric: "tabular-nums" }}>
          {fmtTimecode(playhead, fps)}
        </span>
        <span className="text-[7.5px] font-mono text-muted-foreground/70 leading-none mt-0.5" style={{ fontVariantNumeric: "tabular-nums" }}>
          {String(Math.floor((playhead / 1000) * SAMPLE_RATE)).padStart(9, "0")} smp · {Math.floor((playhead / 1000) * fps)}f
        </span>
      </button>

      <div className="hidden lg:flex flex-col items-center justify-center px-2 h-8 rounded bg-[#08090C]/60 border border-white/5 min-w-[86px]">
        <span className="text-[7px] uppercase tracking-wider text-muted-foreground/60 leading-none">Duration</span>
        <span className="text-[10px] font-mono text-foreground/80 leading-none mt-0.5" style={{ fontVariantNumeric: "tabular-nums" }}>
          {fmtTimecode(duration || 0, fps)}
        </span>
      </div>

      <div className="flex-1" />

      {/* Loop */}
      <button
        type="button"
        title="Loop the selected range"
        aria-pressed={audioState.loopSelection}
        onClick={() => audioStore.setLoopSelection(!audioState.loopSelection)}
        className={cn(
          "w-7 h-7 rounded flex items-center justify-center border transition-colors",
          audioState.loopSelection
            ? "bg-[#A78BFA]/20 text-[#A78BFA] border-[#A78BFA]/40"
            : "text-muted-foreground hover:text-foreground border-transparent hover:bg-white/5",
        )}
      >
        <Repeat className="w-3.5 h-3.5" />
      </button>

      {/* Zoom */}
      <div className="flex items-center gap-1 flex-none">
        <button
          type="button"
          title="Zoom out"
          onClick={() => dispatch(setZoom(Math.max(ZOOM_MIN, zoom / 1.5)))}
          className="w-7 h-7 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
        >
          <ZoomOut className="w-3.5 h-3.5" />
        </button>
        <input
          type="range"
          min={0}
          max={100}
          value={zoomPct}
          onChange={(e) => setZoomPct(Number(e.target.value))}
          title={`Zoom ${(pixelsPerMs * 1000).toFixed(1)} px/s`}
          className="w-24 accent-[#A78BFA] h-1"
        />
        <button
          type="button"
          title="Zoom in"
          onClick={() => dispatch(setZoom(Math.min(ZOOM_MAX, zoom * 1.5)))}
          className="w-7 h-7 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
        >
          <ZoomIn className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          title="Fit to content"
          onClick={() => dispatch(setZoom(fitZoom(Math.max(duration || 1000, 10000))))}
          className="w-7 h-7 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
        >
          <Maximize2 className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
}
