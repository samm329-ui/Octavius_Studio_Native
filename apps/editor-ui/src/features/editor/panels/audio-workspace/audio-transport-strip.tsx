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
  SkipForward,
  Repeat,
  ZoomIn,
  ZoomOut,
  Maximize2,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { useEngineDispatch, useEngineSelector, useEnginePlayhead, useEngineDuration } from "../../engine";
import { setPlaying, setPlayhead, setZoom } from "../../engine/commands";
import { selectFps, selectZoom, selectNaturalEndMs } from "../../engine/selectors";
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
  const naturalEnd = useEngineSelector(selectNaturalEndMs);
  const { state: audioState, store: audioStore } = useAudioEditor();
  const pixelsPerMs = zoomToPixelsPerMs(zoom);

  const zoomPct = Math.round((Math.log(zoom / ZOOM_MIN) / Math.log(ZOOM_MAX / ZOOM_MIN)) * 100);
  const setZoomPct = (pct: number) => {
    const clamped = Math.max(0, Math.min(100, pct));
    dispatch(setZoom(ZOOM_MIN * Math.pow(ZOOM_MAX / ZOOM_MIN, clamped / 100)));
  };

  return (
    <div className="h-12 flex-none flex items-center gap-2 px-3 border-b border-[#20222D] bg-[#151720] select-none">
      {/* Transport cluster — one dominant control, supporting utilities around it */}
      <div className="flex items-center gap-1 flex-none">
        <button
          type="button"
          title="Go to start"
          onClick={() => dispatch(setPlayhead(0))}
          className="w-8 h-8 rounded-md flex items-center justify-center text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04] transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <SkipBack className="w-4 h-4" fill="currentColor" strokeWidth={0} />
        </button>
        <button
          type="button"
          title={isPlaying ? "Pause" : "Play"}
          aria-pressed={isPlaying}
          onClick={() => dispatch(setPlaying(!isPlaying))}
          className="w-9 h-9 rounded-md flex items-center justify-center bg-[#A78BFA] text-[#18122B] hover:bg-[#B8A3FF] transition-colors outline-none focus-visible:ring-2 focus-visible:ring-[#A78BFA]/70"
        >
          {isPlaying ? <Pause className="w-[18px] h-[18px]" fill="currentColor" strokeWidth={0} /> : <Play className="w-[18px] h-[18px] ml-0.5" fill="currentColor" strokeWidth={0} />}
        </button>
        <button
          type="button"
          title="Stop (pause + return to zero)"
          onClick={() => {
            dispatch(setPlaying(false));
            dispatch(setPlayhead(0));
          }}
          className="w-8 h-8 rounded-md flex items-center justify-center text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04] transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <Square className="w-3.5 h-3.5" fill="currentColor" strokeWidth={0} />
        </button>
        <button
          type="button"
          title="Go to end"
          onClick={() => dispatch(setPlayhead(naturalEnd || duration || 0))}
          className="w-8 h-8 rounded-md flex items-center justify-center text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04] transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <SkipForward className="w-4 h-4" fill="currentColor" strokeWidth={0} />
        </button>
      </div>

      {/* Timecode — monospaced, tabular, dominant */}
      <div
        className="flex-none flex flex-col items-start justify-center px-3 h-9 rounded-md bg-[#0D0E14] border border-[#1F212C] min-w-[142px]"
        title="Playhead position"
      >
        <span className="text-[14px] font-mono font-semibold text-[#E7E8EF] leading-none" style={{ fontVariantNumeric: "tabular-nums" }}>
          {fmtTimecode(playhead, fps)}
        </span>
        <span className="text-[8px] font-mono text-[#5C606E] leading-none mt-1" style={{ fontVariantNumeric: "tabular-nums" }}>
          {String(Math.floor((playhead / 1000) * SAMPLE_RATE)).padStart(9, "0")} smp · frame {Math.floor((playhead / 1000) * fps)}
        </span>
      </div>

      {/* Session metadata — sample rate · frame grid · duration */}
      <div className="hidden xl:flex items-center flex-none h-9 rounded-md border border-[#1F212C] bg-[#14151D] divide-x divide-[#1F212C]">
        <div className="flex flex-col items-center justify-center px-3 h-full">
          <span className="text-[8px] font-medium text-[#5C606E] leading-none">Sample rate</span>
          <span className="text-[10px] font-mono text-[#E7E8EF] leading-none mt-1" style={{ fontVariantNumeric: "tabular-nums" }}>{(SAMPLE_RATE / 1000).toFixed(1)} kHz</span>
        </div>
        <div className="flex flex-col items-center justify-center px-3 h-full">
          <span className="text-[8px] font-medium text-[#5C606E] leading-none">Frame grid</span>
          <span className="text-[10px] font-mono text-[#E7E8EF] leading-none mt-1" style={{ fontVariantNumeric: "tabular-nums" }}>{fps} fps</span>
        </div>
        <div className="flex flex-col items-center justify-center px-3 h-full">
          <span className="text-[8px] font-medium text-[#5C606E] leading-none">Duration</span>
          <span className="text-[10px] font-mono text-[#E7E8EF] leading-none mt-1" style={{ fontVariantNumeric: "tabular-nums" }}>{fmtTimecode(duration || 0, fps)}</span>
        </div>
      </div>

      <div className="flex-1" />

      {/* Loop */}
      <button
        type="button"
        title="Loop the selected range"
        aria-pressed={audioState.loopSelection}
        onClick={() => audioStore.setLoopSelection(!audioState.loopSelection)}
        className={cn(
          "w-8 h-8 rounded-md flex items-center justify-center transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60",
          audioState.loopSelection
            ? "bg-[rgba(167,139,250,0.16)] text-[#A78BFA]"
            : "text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04]",
        )}
      >
        <Repeat className="w-4 h-4" />
      </button>

      {/* Zoom */}
      <div className="flex items-center gap-0.5 flex-none">
        <button
          type="button"
          title="Zoom out"
          onClick={() => dispatch(setZoom(Math.max(ZOOM_MIN, zoom / 1.5)))}
          className="w-8 h-8 rounded-md flex items-center justify-center text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04] transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <ZoomOut className="w-4 h-4" />
        </button>
        <input
          type="range"
          min={0}
          max={100}
          value={zoomPct}
          onChange={(e) => setZoomPct(Number(e.target.value))}
          aria-label="Timeline zoom"
          title={`Zoom ${(pixelsPerMs * 1000).toFixed(1)} px/s`}
          className="w-24 accent-[#A78BFA] h-1"
        />
        <button
          type="button"
          title="Zoom in"
          onClick={() => dispatch(setZoom(Math.min(ZOOM_MAX, zoom * 1.5)))}
          className="w-8 h-8 rounded-md flex items-center justify-center text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04] transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <ZoomIn className="w-4 h-4" />
        </button>
        <button
          type="button"
          title="Fit to content"
          onClick={() => dispatch(setZoom(fitZoom(Math.max(duration || 1000, 10000))))}
          className="w-8 h-8 rounded-md flex items-center justify-center text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04] transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <Maximize2 className="w-4 h-4" />
        </button>
      </div>
    </div>
  );
}
