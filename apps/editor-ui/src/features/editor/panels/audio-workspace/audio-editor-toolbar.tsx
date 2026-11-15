"use client";

/**
 * audio-editor-toolbar.tsx — audio editing tools + selection readout.
 *
 * Select / Split / Move / Envelope tools, waveform ↔ spectrogram ↔ combined
 * view modes, and the editing operations that act on the time-range
 * selection (Cut, Copy, Paste, Delete, Silence, Trim, Fade In/Out, Normalize,
 * Loop). Operations are disabled without an active range.
 *
 * The readout shows start/end (seconds, editable), duration, the owning
 * clip and the scope badge. It never lies about what is selected.
 */

import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  MousePointer2,
  Scissors,
  MoveHorizontal,
  AudioLines,
  AudioWaveform,
  Activity,
  Layers,
  X,
  Magnet,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { useEngineSelector } from "../../engine";
import { selectActiveClip, selectSelection, selectAllClips } from "../../engine/selectors";
import { useAudioEditor } from "./audio-editor-store";
import {
  getRangeContext,
  cutRange,
  copyRangeToClipboard,
  pasteRangeAtPlayhead,
  hasRangeClipboard,
  deleteRange,
  silenceRange,
  trimToRange,
  fadeInRange,
  fadeOutRange,
  applyEffectToRange,
  loopRange,
  clearRangeSelection,
  splitAtSelection,
  joinSelectedClips,
} from "../../engine/audio-range-ops";
import { defaultAudioParams, getAudioEffectDef } from "../../data/audio-effects";

const fmtSecs = (ms: number): string => (ms / 1000).toFixed(3);
const fmtDuration = (ms: number): string => {
  const s = ms / 1000;
  const m = Math.floor(s / 60);
  return `${m}:${(s - m * 60).toFixed(3).padStart(6, "0")}`;
};

function ToolButton({
  active,
  onClick,
  title,
  children,
}: {
  active?: boolean;
  onClick: () => void;
  title: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title}
      aria-pressed={active}
      className={cn(
        "w-7 h-7 rounded flex items-center justify-center border transition-colors",
        active
          ? "bg-[#A78BFA]/20 text-[#A78BFA] border-[#A78BFA]/40"
          : "text-muted-foreground hover:text-foreground border-transparent hover:bg-white/5",
      )}
    >
      {children}
    </button>
  );
}

function OpButton({
  onClick,
  disabled,
  title,
  children,
}: {
  onClick: () => void;
  disabled?: boolean;
  title: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={title}
      className="h-6 px-1.5 rounded text-[9px] font-semibold uppercase tracking-wide text-foreground/80 hover:text-foreground hover:bg-white/5 border border-transparent hover:border-white/10 disabled:opacity-30 disabled:pointer-events-none transition-colors"
    >
      {children}
    </button>
  );
}

export function AudioEditorToolbar() {
  const { state, store } = useAudioEditor();
  const activeClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);
  const [, forceTick] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  // Re-read range presence each render — selection lives in the external store.
  const ctx = getRangeContext();
  const rangeActive = ctx !== null;
  const clip =
    activeClip ??
    (selection.length > 0 ? allClips.find((c) => c.id === selection[0]) : undefined) ??
    null;
  const visible = clip ? Math.max(0, clip.display.to - clip.display.from) : 0;

  useEffect(() => {
    inputRef.current?.setAttribute("input-mode", "decimal");
  }, []);

  const setEdge = useCallback(
    (edge: "start" | "end", seconds: number) => {
      if (!clip) return;
      const ms = Math.max(0, seconds * 1000);
      const current = ctx
        ? { ...ctx }
        : { startMs: 0, endMs: visible };
      const startMs = edge === "start" ? Math.min(ms, current.endMs - 10) : current.startMs;
      const endMs = edge === "end" ? Math.max(ms, current.startMs + 10) : current.endMs;
      store.updateRangeSelection(clip.id, startMs, endMs);
    },
    [clip, ctx, store, visible],
  );

  const applyNormalizeToRange = useCallback(() => {
    const def = getAudioEffectDef("normalize");
    const params = def ? defaultAudioParams(def) : {};
    applyEffectToRange("normalize", params);
  }, []);

  const spectralHint =
    state.spectralSelection != null
      ? ` · ${Math.round(state.spectralSelection.lowHz)}–${Math.round(state.spectralSelection.highHz)} Hz`
      : "";

  return (
    <div className="h-9 flex-none flex items-center gap-1.5 px-2 border-b border-border/40 bg-[#0E1015] select-none overflow-x-auto scrollbar-none">
      {/* Tools */}
      <div className="flex items-center gap-0.5 flex-none">
        <ToolButton active={state.tool === "select"} onClick={() => store.setTool("select")} title="Select — drag on a clip to select a time range (V)">
          <MousePointer2 className="w-3.5 h-3.5" />
        </ToolButton>
        <ToolButton active={state.tool === "split"} onClick={() => store.setTool("split")} title="Split — click a clip to cut at the cursor (S)">
          <Scissors className="w-3.5 h-3.5" />
        </ToolButton>
        <ToolButton active={state.tool === "move"} onClick={() => store.setTool("move")} title="Move — drag clips to move them (M)">
          <MoveHorizontal className="w-3.5 h-3.5" />
        </ToolButton>
        <ToolButton active={state.tool === "envelope"} onClick={() => store.setTool("envelope")} title="Envelope — select a range, then Fade In/Out to shape it (E)">
          <AudioLines className="w-3.5 h-3.5" />
        </ToolButton>
        <ToolButton
          active={state.snapEnabled}
          onClick={() => store.setSnapEnabled(!state.snapEnabled)}
          title="Snap (clip edges, playhead, 10 ms grid)"
        >
          <Magnet className="w-3.5 h-3.5" />
        </ToolButton>
      </div>

      <div className="w-px h-5 bg-white/8 flex-none" />

      {/* View modes */}
      <div className="flex items-center gap-0.5 flex-none" title="Clip view mode">
        <ToolButton active={state.viewMode === "waveform"} onClick={() => store.setViewMode("waveform")} title="Waveform view">
          <AudioWaveform className="w-3.5 h-3.5" />
        </ToolButton>
        <ToolButton active={state.viewMode === "spectrogram"} onClick={() => store.setViewMode("spectrogram")} title="Spectrogram view — drag for a time-frequency selection">
          <Activity className="w-3.5 h-3.5" />
        </ToolButton>
        <ToolButton active={state.viewMode === "combined"} onClick={() => store.setViewMode("combined")} title="Combined waveform + spectrogram">
          <Layers className="w-3.5 h-3.5" />
        </ToolButton>
      </div>

      <div className="w-px h-5 bg-white/8 flex-none" />

      {/* Editing operations */}
      <div className="flex items-center gap-0.5 flex-none">
        <OpButton onClick={cutRange} disabled={!rangeActive} title="Cut the selected range (copies it first)">Cut</OpButton>
        <OpButton onClick={copyRangeToClipboard} disabled={!rangeActive} title="Copy the selected range">Copy</OpButton>
        <OpButton onClick={pasteRangeAtPlayhead} disabled={!hasRangeClipboard()} title="Paste the copied range at the playhead">Paste</OpButton>
        <OpButton onClick={deleteRange} disabled={!rangeActive} title="Delete the selected range">Delete</OpButton>
        <OpButton onClick={silenceRange} disabled={!rangeActive} title="Replace the selected range with silence">Silence</OpButton>
        <OpButton onClick={trimToRange} disabled={!rangeActive} title="Keep only the selected range">Trim</OpButton>
        <OpButton onClick={splitAtSelection} disabled={!rangeActive} title="Split the clip at both selection boundaries">Split</OpButton>
        <OpButton onClick={joinSelectedClips} title="Join two selected adjacent clips (same track, no effects)">Join</OpButton>
        <OpButton onClick={fadeInRange} disabled={!rangeActive} title="Fade in the selected range">Fade In</OpButton>
        <OpButton onClick={fadeOutRange} disabled={!rangeActive} title="Fade out the selected range">Fade Out</OpButton>
        <OpButton onClick={applyNormalizeToRange} disabled={!rangeActive} title="Normalize only the selected range">Normalize</OpButton>
        <OpButton onClick={() => loopRange()} disabled={!rangeActive} title="Loop the selected range for audition">Loop</OpButton>
      </div>

      <div className="flex-1 min-w-3" />

      {/* Selection readout */}
      {rangeActive && ctx ? (
        <div className="flex items-center gap-1.5 flex-none h-7 px-2 rounded bg-[#A78BFA]/8 border border-[#A78BFA]/25">
          <span className="text-[8px] font-bold uppercase tracking-wider text-[#A78BFA]">Range</span>
          <input
            ref={inputRef}
            type="number"
            step={0.001}
            min={0}
            value={fmtSecs(ctx.startMs)}
            onChange={(e) => setEdge("start", Number(e.target.value))}
            className="w-14 bg-transparent border-b border-[#A78BFA]/40 text-[10px] font-mono text-[#C4B5FD] focus:outline-none text-right"
            aria-label="Selection start (seconds)"
          />
          <span className="text-[9px] text-muted-foreground">→</span>
          <input
            type="number"
            step={0.001}
            min={0}
            value={fmtSecs(ctx.endMs)}
            onChange={(e) => setEdge("end", Number(e.target.value))}
            className="w-14 bg-transparent border-b border-[#A78BFA]/40 text-[10px] font-mono text-[#C4B5FD] focus:outline-none text-right"
            aria-label="Selection end (seconds)"
          />
          <span className="text-[8.5px] font-mono text-foreground/80 whitespace-nowrap">
            {fmtDuration(ctx.endMs - ctx.startMs)} · {String(Math.floor(((ctx.endMs - ctx.startMs) / 1000) * 48000))}smp
          </span>
          {state.spectralSelection && (
            <span className="text-[8.5px] font-mono text-[#7DD3FC] whitespace-nowrap" title="Spectral selection band">
              {Math.round(state.spectralSelection.lowHz)}–{Math.round(state.spectralSelection.highHz)} Hz
            </span>
          )}
          <span className="text-[8px] text-muted-foreground/70 max-w-[120px] truncate hidden xl:inline" title={ctx.clip.name}>
            {ctx.clip.name}
          </span>
          <button
            type="button"
            onClick={() => {
              clearRangeSelection();
              forceTick((v) => v + 1);
            }}
            title="Clear selection (Esc)"
            className="w-5 h-5 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
          >
            <X className="w-3 h-3" />
          </button>
        </div>
      ) : (
        <span className="text-[9px] text-muted-foreground/60 whitespace-nowrap hidden md:block">
          Drag on a clip to select a range{spectralHint} · double-click a clip to select it all
        </span>
      )}
    </div>
  );
}
