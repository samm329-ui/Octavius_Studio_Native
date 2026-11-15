"use client";

/**
 * keyframe-editor-strip.tsx
 * ─────────────────────────
 * Expandable horizontal animation editor integrated beneath the timeline.
 * Hidden until opened (MediaToolbar toggle, the navigator's Expand button,
 * or the strip's close button) via the `timeline-keyframe-editor-toggle`
 * window event — it is never visible unless the user asks for it.
 *
 * Layout: sticky property column (track list, selection) on the left,
 * horizontally scrollable, frame-aware ruler + keyframe lanes on the right.
 * All data reads/writes go through the shared keyframe store and selection
 * model, so this strip, the narrow Keyframes dock and the Curve tab always
 * show the same animation state.
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { Diamond, ChevronLeft, ChevronRight, Plus, Trash2, X, ZoomIn, ZoomOut, Maximize2 } from "lucide-react";
import { useEngineSelector, useEngineDispatch } from "../engine/engine-provider";
import type { Clip } from "../engine/engine-core";
import { selectActiveClip, selectFps, selectPlayheadTime, selectSelection } from "../engine/selectors";
import { setPlayhead } from "../engine/commands";
import { driveNativeTransport } from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";
import {
  useKeyframeStore,
  getKeyframesVersion,
  getAnimatedPropertiesForClip,
  type PropertyId,
} from "../store/use-keyframe-store";
import { useKeyframeSelection } from "../store/use-keyframe-selection";
import { engineStore } from "../engine/engine-core";
import { formatTimecode } from "../utils/time";
import { MOTION_PROPERTIES } from "./keyframe-panel";
import KeyframeStripRuler from "./keyframe-strip-ruler";
import KeyframeTimelineLane from "./components/keyframe-timeline-lane";

const LEFT_COL_PX = 176;
const MIN_HEIGHT = 150;
const MAX_HEIGHT = 320;
const DEFAULT_HEIGHT = 210;
const HEADER_H = 30;
const LANE_H = 26;
const MIN_PX_PER_SEC = 20;
const MAX_PX_PER_SEC = 1400;

const laneColors: Record<string, string> = {
  video: "#8B6FE8", audio: "#5B7290", text: "#7C5CFF", caption: "#A3A3A3", image: "#7C5CFF",
};

export const KeyframeEditorStrip: React.FC<{ onClose: () => void }> = ({ onClose }) => {
  const dispatch = useEngineDispatch();
  const clip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector((p) => (p as { clips?: Record<string, Clip> }).clips ?? {});
  const activeClip: Clip | null = clip ?? (selection.length > 0 ? allClips[selection[0]] ?? null : null);
  const fpsRaw = useEngineSelector(selectFps);
  const fps = fpsRaw > 0 && Number.isFinite(fpsRaw) ? fpsRaw : 30;
  const playheadTime = useEngineSelector(selectPlayheadTime, { skipPlayhead: false });

  const keyframeStore = useKeyframeStore();
  const { getTrack, addKeyframe, getValue, removeKeyframe, keyframesByClip } = keyframeStore;
  const keyframesVersion = getKeyframesVersion();
  const { selected, selectedProperty, selectProperty, selectKeyframe, clearSelection } = useKeyframeSelection();

  const [height, setHeight] = useState(DEFAULT_HEIGHT);
  const [pxPerSecond, setPxPerSecond] = useState(150);
  const scrollRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ startY: number; startH: number } | null>(null);

  const activeClipId = activeClip?.id ?? null;
  const discovered = useMemo(
    () => (activeClipId ? getAnimatedPropertiesForClip(activeClipId) : []),
    [activeClipId, keyframesVersion],
  );
  const animatedPaths = useMemo(() => new Set(discovered.map((d) => d.path)), [discovered]);

  const rows = useMemo(() => {
    const out: { path: string; label: string }[] = [];
    for (const p of MOTION_PROPERTIES) {
      if (animatedPaths.has(p.key)) out.push({ path: p.key, label: p.label });
    }
    for (const d of discovered) {
      if (out.some((r) => r.path === d.path)) continue;
      out.push({ path: d.path, label: d.group === "effects" ? `${d.effectName ?? d.effectId} · ${d.label}` : d.label });
    }
    return out;
  }, [discovered, animatedPaths]);

  const clipFrom = activeClip?.display?.from ?? 0;
  const clipTo = activeClip?.display?.to ?? 0;
  const clipDuration = Math.max(0, clipTo - clipFrom);
  const clipDurationSec = clipDuration / 1000;
  const totalWidth = Math.max(240, clipDurationSec * pxPerSecond);
  const localPlayhead = playheadTime - clipFrom;
  const playheadX = Math.max(0, localPlayhead) * (pxPerSecond / 1000);
  const keyframeEps = Math.max(8, 1000 / fps / 2);

  // Vertical fit: fill the available horizontal scroll width with the clip range.
  const fitToClip = useCallback(() => {
    const el = scrollRef.current;
    if (!el || clipDurationSec <= 0) return;
    setPxPerSecond(Math.max(MIN_PX_PER_SEC, Math.min(MAX_PX_PER_SEC, (el.clientWidth - LEFT_COL_PX - 32) / clipDurationSec)));
  }, [clipDurationSec]);

  const scrollToSelection = useCallback(() => {
    const el = scrollRef.current;
    if (!el || !selectedProperty) return;
    el.scrollTop = Math.max(0, rows.findIndex((r) => r.path === selectedProperty) * LANE_H - LANE_H);
  }, [rows, selectedProperty]);

  useEffect(() => { scrollToSelection(); }, [scrollToSelection]);

  const handleSeek = useCallback(
    (timeMs: number) => {
      dispatch(setPlayhead(timeMs));
      void driveNativeTransport({ type: "seek", timeMs });
      driveNativeAudio({ type: "seek", timeMs });
    },
    [dispatch],
  );

  // Keyframe navigation (property-scoped when one is selected, else all).
  const getKeyframeTimes = (prop: string | null): { time: number; path: string }[] => {
    const clipKFs = activeClip ? keyframesByClip[activeClip.id] ?? {} : {};
    const out: { time: number; path: string }[] = [];
    for (const [path, track] of Object.entries(clipKFs)) {
      if (!track?.keyframes?.length) continue;
      if (prop && path !== prop) continue;
      for (const k of track.keyframes) out.push({ time: k.time, path });
    }
    return out.sort((a, b) => a.time - b.time);
  };

  const jumpKeyframe = (dir: 1 | -1) => {
    const list = getKeyframeTimes(selectedProperty ?? null);
    const target =
      dir === 1
        ? list.find((t) => t.time > Math.max(0, localPlayhead) + 0.5)
        : [...list].reverse().find((t) => t.time < Math.max(0, localPlayhead) - 0.5);
    if (!target) return;
    const kf = getTrack(activeClip!.id, target.path)?.keyframes.find((k) => k.time === target.time);
    if (!kf) return;
    selectProperty(target.path);
    selectKeyframe({ clipId: activeClip!.id, property: target.path, keyframeId: kf.id });
    handleSeek(clipFrom + target.time);
  };

  const handleAddKeyframe = () => {
    if (!activeClip) return;
    const path = selectedProperty ?? "positionX";
    const local = Math.max(0, Math.round(localPlayhead));
    addKeyframe(activeClip.id, path, local, getValue(activeClip.id, path, local));
    selectProperty(path);
  };

  const handleDeleteKeyframe = () => {
    if (!activeClip) return;
    let targets = selected.filter((r) => r.clipId === activeClip.id);
    if (targets.length === 0) {
      const list = getKeyframeTimes(selectedProperty ?? null);
      let best: { time: number; path: string } | null = null;
      for (const t of list) {
        if (Math.abs(t.time - localPlayhead) > keyframeEps) continue;
        if (!best || Math.abs(t.time - localPlayhead) < Math.abs(best.time - localPlayhead)) best = t;
      }
      if (best) {
        const kf = getTrack(activeClip.id, best.path)?.keyframes.find((k) => k.time === best!.time);
        targets = kf ? [{ clipId: activeClip.id, property: best.path, keyframeId: kf.id }] : [];
      }
    }
    for (const t of targets) removeKeyframe(activeClip.id, t.property, t.keyframeId);
    if (targets.length > 0) clearSelection();
  };

  const hasPrevKf = getKeyframeTimes(selectedProperty ?? null).some((t) => t.time < Math.max(0, localPlayhead) - 0.5);
  const hasNextKf = getKeyframeTimes(selectedProperty ?? null).some((t) => t.time > Math.max(0, localPlayhead) + 0.5);

  const startResize = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    dragRef.current = { startY: e.clientY, startH: height };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };
  const onResizeMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d) return;
    setHeight(Math.max(MIN_HEIGHT, Math.min(MAX_HEIGHT, d.startH + (d.startY - e.clientY))));
  };
  const endResize = () => { dragRef.current = null; };

  const toolBtn =
    "w-6 h-6 flex items-center justify-center rounded-md text-muted-foreground/70 hover:text-foreground hover:bg-white/[0.05] transition-colors disabled:opacity-25 disabled:pointer-events-none";

  return (
    <div
      className="flex-none border-t border-[#2E2E37] bg-[#141419] flex flex-col min-h-0 select-none"
      style={{ height: `min(${height}px, 42%)` }}
    >
      {/* Drag-to-resize handle */}
      <div
        role="separator"
        aria-orientation="horizontal"
        aria-label="Resize Keyframe Editor"
        className="h-[5px] -mt-px cursor-row-resize flex items-center justify-center group shrink-0 hover:bg-primary/20 transition-colors"
        onPointerDown={startResize}
        onPointerMove={onResizeMove}
        onPointerUp={endResize}
        onPointerCancel={endResize}
      >
        <div className="h-[3px] w-10 rounded-full bg-white/10 group-hover:bg-primary/40 transition-colors" />
      </div>

      {/* Header: clip identity · keyframe navigation · zoom · close */}
      <div className="flex items-center gap-1 px-2 shrink-0" style={{ height: HEADER_H }}>
        <Diamond className="w-3 h-3 text-primary/80 shrink-0" fill="currentColor" strokeWidth={1.6} />
        <span className="text-[9px] font-semibold uppercase tracking-[0.08em] text-muted-foreground/60 shrink-0 mr-1">
          Keyframe Editor
        </span>
        {activeClip ? (
          <>
            <span className="w-1.5 h-1.5 rounded-full shrink-0" style={{ background: laneColors[activeClip.type] ?? "#353437" }} title={activeClip.type} />
            <span className="text-[10px] font-medium text-white/80 truncate max-w-[160px]" title={activeClip.name}>
              {activeClip.name}
            </span>
          </>
        ) : (
          <span className="text-[10px] text-muted-foreground/50">No clip selected</span>
        )}

        <div aria-hidden="true" className="h-3.5 w-px bg-white/[0.08] mx-1" />
        <button type="button" onClick={() => jumpKeyframe(-1)} disabled={!hasPrevKf} className={toolBtn} title="Previous keyframe" aria-label="Previous keyframe">
          <ChevronLeft className="w-4 h-4" strokeWidth={2} />
        </button>
        <button type="button" onClick={handleAddKeyframe} className={cn(toolBtn, "text-primary/80 hover:text-primary hover:bg-primary/10")} title="Add keyframe at playhead" aria-label="Add keyframe at playhead">
          <Plus className="w-4 h-4" strokeWidth={2.2} />
        </button>
        <button type="button" onClick={() => jumpKeyframe(1)} disabled={!hasNextKf} className={toolBtn} title="Next keyframe" aria-label="Next keyframe">
          <ChevronRight className="w-4 h-4" strokeWidth={2} />
        </button>
        <button type="button" onClick={handleDeleteKeyframe} className={cn(toolBtn, "hover:text-red-400 hover:bg-red-500/10")} title="Delete keyframe" aria-label="Delete keyframe">
          <Trash2 className="w-3.5 h-3.5" strokeWidth={1.8} />
        </button>
        <div aria-hidden="true" className="h-3.5 w-px bg-white/[0.08] mx-1" />
        <span className="text-[10px] font-mono tabular-nums text-zinc-400 shrink-0">{formatTimecode(playheadTime, fps)}</span>
        <div className="flex-1" />
        <button type="button" onClick={() => setPxPerSecond((v) => Math.max(MIN_PX_PER_SEC, Math.round(v * 0.7)))} className={toolBtn} title="Zoom out" aria-label="Zoom out">
          <ZoomOut className="w-3.5 h-3.5" strokeWidth={2} />
        </button>
        <button type="button" onClick={() => setPxPerSecond((v) => Math.min(MAX_PX_PER_SEC, Math.round(v * 1.4)))} className={toolBtn} title="Zoom in" aria-label="Zoom in">
          <ZoomIn className="w-3.5 h-3.5" strokeWidth={2} />
        </button>
        <button type="button" onClick={fitToClip} className={toolBtn} title="Fit clip animation" aria-label="Fit clip animation">
          <Maximize2 className="w-3 h-3" strokeWidth={2} />
        </button>
        <div aria-hidden="true" className="h-3.5 w-px bg-white/[0.08] mx-1" />
        <button type="button" onClick={onClose} className={toolBtn} title="Close Keyframe Editor" aria-label="Close Keyframe Editor">
          <X className="w-4 h-4" strokeWidth={2} />
        </button>
      </div>

      {/* Body: sticky property column + horizontally scrollable tracks */}
      <div ref={scrollRef} className="relative flex-1 min-h-0 overflow-auto no-scrollbar">
        {!activeClip ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
            <Diamond className="w-6 h-6 text-white/15" strokeWidth={1.5} />
            <p className="text-[10px] text-muted-foreground/60">Select a clip to edit its animation tracks.</p>
          </div>
        ) : rows.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
            <Diamond className="w-6 h-6 text-white/15" strokeWidth={1.5} />
            <p className="text-[11px] font-medium text-white/60">No animated properties yet</p>
            <p className="text-[9px] leading-relaxed text-muted-foreground/50 max-w-[280px]">
              Enable the stopwatch on any property in the Inspector, or press the + button while a property is selected.
            </p>
          </div>
        ) : (
          <div className="relative" style={{ width: LEFT_COL_PX + totalWidth, minWidth: "100%" }}>
            <KeyframeStripRuler
              durationSec={clipDurationSec}
              leftColumnPx={LEFT_COL_PX}
              totalWidthPx={totalWidth}
              pxPerSecond={pxPerSecond}
              fps={fps}
              onSeekFraction={(fraction) => handleSeek(clipFrom + fraction * clipDuration)}
            />

            {/* Lanes */}
            {rows.map((row) => {
              const isSelected = selectedProperty === row.path;
              const track = getTrack(activeClip.id, row.path);
              const count = track?.keyframes.length ?? 0;
              return (
                <div
                  key={row.path}
                  className={cn(
                    "flex border-b border-white/[0.04] transition-colors",
                    isSelected && "bg-primary/[0.05]"
                  )}
                  style={{ height: LANE_H }}
                >
                  <button
                    type="button"
                    onClick={() => selectProperty(row.path)}
                    data-kf-row={row.path}
                    className="sticky left-0 z-10 w-44 flex-none flex items-center gap-1.5 px-2 bg-[#141419] border-r border-[#2E2E37] text-left hover:bg-white/[0.03] transition-colors"
                    title={`${row.label} — ${count} keyframe${count === 1 ? "" : "s"}`}
                    aria-pressed={isSelected}
                  >
                    <Diamond className="w-2.5 h-2.5 shrink-0 text-primary/80" fill="currentColor" strokeWidth={1.5} />
                    <span className={cn("flex-1 min-w-0 truncate text-[10px]", isSelected ? "text-foreground" : "text-white/60")}>
                      {row.label}
                    </span>
                    <span className="text-[8px] tabular-nums text-primary/60 shrink-0">{count}</span>
                  </button>
                  <div className="relative" style={{ width: totalWidth }}>
                    <KeyframeTimelineLane
                      clipId={activeClip.id}
                      property={row.path as PropertyId}
                      clipFromMs={clipFrom}
                      clipToMs={clipTo}
                      currentTimeMs={playheadTime}
                      isSelected={isSelected}
                      onSelect={() => selectProperty(row.path)}
                      onSeek={handleSeek}
                      height={LANE_H}
                      fps={fps}
                      onSelectKeyframe={(kfId) => {
                        selectProperty(row.path);
                        selectKeyframe({ clipId: activeClip.id, property: row.path, keyframeId: kfId });
                      }}
                    />
                  </div>
                </div>
              );
            })}

            {/* Playhead */}
            <div
              aria-hidden="true"
              className="absolute top-0 bottom-0 w-px bg-primary/70 pointer-events-none z-10"
              style={{ left: LEFT_COL_PX + Math.max(0, localPlayhead) * (pxPerSecond / 1000) }}
            />
          </div>
        )}
      </div>
    </div>
  );
};

export default KeyframeEditorStrip;
