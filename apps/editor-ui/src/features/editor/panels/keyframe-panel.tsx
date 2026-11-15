"use client";

/**
 * KeyframePanel â€” DYNAMIC, data-driven keyframe editing surface.
 *
 * The panel is driven by ACTUAL keyframe data via
 * `getAnimatedPropertiesForClip(clipId)` + the property registry â€” never a
 * hardcoded effect list. Animate any effect param through its stopwatch and
 * it appears here automatically, grouped under its effect's name:
 *
 *   Motion            (always shown â€” built-in transform properties)
 *   Adjustments       (blur/brightness/contrast/saturation when animated)
 *   Crop / Audio      (when animated)
 *   Effects
 *     â”œâ”€ Gaussian Blur
 *     â”‚   â””â”€ Bluriness        â—†â”€â”€â”€â”€â—†â”€â”€â”€â”€â—†
 *     â””â”€ Lumetri Color
 *         â””â”€ Exposure         â—†â”€â”€â”€â”€â—†
 *
 * Workflow guarantees (spec â€” "next definition-of-done"):
 *   - Stopwatch/keyframe creation uses canonical clip-local playhead time.
 *   - Unlimited keyframes per property.
 *   - Double-click a lane â†’ new keyframe at that exact time.
 *   - Clicking a â—† selects it AND moves the playhead there, so the value
 *     editor targets exactly that keyframe (panel â†” controls sync).
 */

import React, { useCallback, useMemo, useRef } from "react";
import { cn } from "@/lib/utils";
import { Diamond, ChevronLeft, ChevronRight, ChevronDown, Trash2, Plus, PanelBottomOpen } from "lucide-react";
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
  type DiscoveredProperty,
  type PropertyGroup,
} from "../store/use-keyframe-store";
import { useKeyframeSelection, useKeyframePanelFocus } from "../store/use-keyframe-selection";
import { engineStore } from "../engine/engine-core";
import KeyframeTimelineLane from "./components/keyframe-timeline-lane";
import SelectedKeyframeDetail from "./components/selected-keyframe-detail";

/** Label-gutter width shared by the ruler and every lane (keeps them aligned). */
const LANE_GUTTER_PX = 80;

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Built-in Motion rows (always available â€” this is how animation starts)
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

export const MOTION_PROPERTIES: {
  key: PropertyId;
  label: string;
  min: number;
  max: number;
  step: number;
  unit: string;
}[] = [
  { key: "positionX", label: "Position X", min: -4000, max: 4000, step: 1, unit: "px" },
  { key: "positionY", label: "Position Y", min: -4000, max: 4000, step: 1, unit: "px" },
  { key: "scale", label: "Scale", min: 1, max: 500, step: 1, unit: "%" },
  { key: "rotation", label: "Rotation", min: -360, max: 360, step: 0.1, unit: "Â°" },
  { key: "anchorX", label: "Anchor X", min: 0, max: 100, step: 1, unit: "%" },
  { key: "anchorY", label: "Anchor Y", min: 0, max: 100, step: 1, unit: "%" },
  { key: "opacity", label: "Opacity", min: 0, max: 100, step: 1, unit: "%" },
];

/** Live static value of a built-in transform property (pre-animation). */
function staticMotionValue(clipId: string, property: PropertyId): number {
  try {
    const state = engineStore.getState() as unknown as {
      clips?: Record<string, { transform?: Record<string, number> }>;
    };
    const clip = state.clips?.[clipId];
    if (!clip) return 0;
    const t = clip.transform ?? {};
    switch (property) {
      case "positionX": return Number(t.x ?? 0);
      case "positionY": return Number(t.y ?? 0);
      case "scale": return Number(t.scaleX ?? 1) * 100;
      case "rotation": return Number(t.rotate ?? 0);
      case "anchorX": return Number(t.anchorX ?? 0.5) * 100;
      case "anchorY": return Number(t.anchorY ?? 0.5) * 100;
      case "opacity": return Math.min(100, Math.max(0, Number(t.opacity ?? 1) * 100));
      default: return 0;
    }
  } catch {
    return 0;
  }
}

function keyframeToTransform(
  property: PropertyId,
  value: number
): Partial<Record<string, number>> | null {
  switch (property) {
    case "positionX": return { x: value };
    case "positionY": return { y: value };
    case "rotation": return { rotate: value };
    case "opacity": return { opacity: Math.min(1, Math.max(0, value / 100)) };
    case "scale": return { scaleX: value / 100, scaleY: value / 100 };
    case "anchorX": return { anchorX: Math.min(1, Math.max(0, value / 100)) };
    case "anchorY": return { anchorY: Math.min(1, Math.max(0, value / 100)) };
    default: return null;
  }
}

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Keyframe Panel
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

const GROUP_ORDER: PropertyGroup[] = ["motion", "adjustments", "crop", "audio", "effects", "masks", "other"];
const GROUP_LABELS: Record<PropertyGroup, string> = {
  motion: "Motion",
  adjustments: "Adjustments",
  crop: "Crop",
  audio: "Audio",
  effects: "Effects",
  masks: "Masks",
  other: "Other",
};

const KeyframePanel: React.FC = () => {
  // Multi-select parity with EffectControlsPanel: selectActiveClip returns
  // null when 2+ clips are selected â€” fall back to the first selected clip
  // so the panel is NEVER blank in that state.
  const clip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector((p) => {
    const s = p as { clips?: Record<string, Clip> };
    return s.clips ?? {};
  });
  const activeClip: Clip | null =
    clip ?? (selection.length > 0 ? allClips[selection[0]] ?? null : null);
  const fps = useEngineSelector(selectFps);
  const playheadTime = useEngineSelector(selectPlayheadTime, { skipPlayhead: false });
  const dispatch = useEngineDispatch();

  // Subscribe to keyframe data so discovery re-runs when tracks change.
  const keyframeStore = useKeyframeStore();
  const { getTrack, addKeyframe, getValue, removeKeyframe, keyframesByClip } = keyframeStore;
  // Bumped by every keyframe-data mutation. Read as a primitive so it can key
  // the discovery memo below; `useKeyframeStore()` only guarantees the
  // re-render, not a value to depend on.
  const keyframesVersion = getKeyframesVersion();

  const { selected, selectedProperty, selectProperty, selectKeyframe, clearSelection } = useKeyframeSelection();
  const [timelineCollapsed, setTimelineCollapsed] = React.useState(true);

  // When a stopwatch anywhere in the app ENABLES animation it requests panel
  // focus: select that property so its lane is front-and-center, and scroll the
  // property row into view.
  const rowsScrollRef = React.useRef<HTMLDivElement | null>(null);
  const focus = useKeyframePanelFocus();
  const lastFocusSeq = React.useRef(0);
  React.useEffect(() => {
    if (!focus || focus.seq === lastFocusSeq.current) return;
    lastFocusSeq.current = focus.seq;
    selectProperty(focus.property);
    // Scroll the property row into view.
    requestAnimationFrame(() => {
      rowsScrollRef.current
        ?.querySelector(`[data-kf-row="${CSS.escape(focus.property)}"]`)
        ?.scrollIntoView({ block: "nearest" });
    });
  }, [focus, selectProperty]);

  const handleSeek = useCallback(
    (timeMs: number) => {
      dispatch(setPlayhead(timeMs));
      void driveNativeTransport({ type: "seek", timeMs });
      driveNativeAudio({ type: "seek", timeMs });
    },
    [dispatch]
  );

  // Data-driven discovery over the ACTUAL keyframe tracks (spec §2).
  //
  // MEMOIZED (Phase 2). `getAnimatedPropertiesForClip` reads module state, so
  // the old unconditional call produced a FRESH array on every render — and
  // this component re-renders on every playhead tick. That not only re-walked
  // the registry 30x/sec, it also handed a new identity to the two memos below,
  // so `grouped` and `animatedPaths` recomputed on every tick as well. The
  // inputs are the selected clip and the keyframe-data version; nothing else
  // can change what is animated.
  const activeClipId = activeClip?.id ?? null;
  const discovered = useMemo(
    () => (activeClipId ? getAnimatedPropertiesForClip(activeClipId) : []),
    [activeClipId, keyframesVersion],
  );

  const grouped = useMemo(() => {
    const map = new Map<PropertyGroup, DiscoveredProperty[]>();
    for (const p of discovered) {
      const arr = map.get(p.group) ?? [];
      arr.push(p);
      map.set(p.group, arr);
    }
    // Effects sub-grouped by effect instance name.
    const effectsByEffect = new Map<string, DiscoveredProperty[]>();
    for (const p of map.get("effects") ?? []) {
      const key = `${p.effectName ?? p.effectId ?? "?"}|${p.effectId ?? "?"}`;
      const arr = effectsByEffect.get(key) ?? [];
      arr.push(p);
      effectsByEffect.set(key, arr);
    }
    return { map, effectsByEffect };
  }, [discovered]);

  // Lanes: everything ANIMATED (motion built-ins with tracks + discovered),
  // automatically appearing/disappearing with the data.
  const animatedPaths = useMemo(() => {
    const set = new Set(discovered.map((d) => d.path));
    return set;
  }, [discovered]);

  if (!activeClip) {
    return (
      <div className="flex flex-col items-center justify-center h-full gap-3 px-6 text-center">
        <div className="w-8 h-8 rounded-full bg-white/[0.04] border border-white/[0.06] flex items-center justify-center">
          <Diamond className="w-3.5 h-3.5 text-white/20" strokeWidth={1.6} />
        </div>
        <p className="text-[11px] leading-relaxed tracking-[-0.01em] text-white/35 max-w-[200px]">Select a clip to edit keyframes</p>
      </div>
    );
  }

  const clipFrom = activeClip.display?.from ?? 0;
  const clipTo = activeClip.display?.to ?? 0;
  const currentTimeMs = playheadTime;
  const localPlayhead = Math.max(0, currentTimeMs - clipFrom);
  const keyframeEps = Math.max(8, 1000 / Math.max(1, fps) / 2);

  // All keyframe times on this clip, sorted, optionally property-scoped —
  // shared by the header navigation and the delete action.
  const getKeyframeTimes = (prop: string | null): { time: number; path: string }[] => {
    const clipKFs = keyframesByClip[activeClip.id] ?? {};
    const out: { time: number; path: string }[] = [];
    for (const [path, track] of Object.entries(clipKFs)) {
      if (!track?.keyframes?.length) continue;
      if (prop && path !== prop) continue;
      for (const k of track.keyframes) out.push({ time: k.time, path });
    }
    out.sort((a, b) => a.time - b.time);
    return out;
  };

  const keyframesByPropertyScope = (prop: string | null) => getKeyframeTimes(prop ?? null);
  const hasPrevKf = keyframesByPropertyScope(selectedProperty ?? null).some((t) => t.time < localPlayhead - 0.5);
  const hasNextKf = keyframesByPropertyScope(selectedProperty ?? null).some((t) => t.time > localPlayhead + 0.5);

  const jumpKeyframe = (dir: 1 | -1) => {
    const list = getKeyframeTimes(selectedProperty ?? null);
    const target =
      dir === 1
        ? list.find((t) => t.time > localPlayhead + 0.5)
        : [...list].reverse().find((t) => t.time < localPlayhead - 0.5);
    if (!target) return;
    const track = getTrack(activeClip.id, target.path);
    const kf = track?.keyframes.find((k) => k.time === target.time);
    if (!kf) return;
    selectProperty(target.path);
    selectKeyframe({ clipId: activeClip.id, property: target.path, keyframeId: kf.id });
    handleSeek(clipFrom + target.time);
  };

  const handleAddKeyframe = () => {
    const path = selectedProperty ?? "positionX";
    const local = Math.max(0, Math.round(localPlayhead));
    const value = getValue(activeClip.id, path, local);
    addKeyframe(activeClip.id, path, local, value);
    selectProperty(path);
  };

  const handleDeleteKeyframe = () => {
    let targets = selected.filter((r) => r.clipId === activeClip.id);
    if (targets.length === 0) {
      // Delete the keyframe nearest the playhead (property-scoped when one is selected).
      const list = getKeyframeTimes(selectedProperty ?? null);
      let best: { time: number; path: string } | null = null;
      for (const t of list) {
        if (Math.abs(t.time - localPlayhead) > keyframeEps) continue;
        if (!best || Math.abs(t.time - localPlayhead) < Math.abs(best.time - localPlayhead)) best = t;
      }
      if (best) {
        const path = best.path;
        targets = [
          {
            clipId: activeClip.id,
            property: path,
            keyframeId: getTrack(activeClip.id, path)?.keyframes.find((k) => k.time === best!.time)?.id ?? "",
          },
        ].filter((t) => t.keyframeId);
      }
    }
    for (const t of targets) removeKeyframe(activeClip.id, t.property, t.keyframeId);
    if (targets.length > 0) clearSelection();
  };

  const renderNavRow = (path: string, label: string) => {
    const track = getTrack(activeClip.id, path);
    const count = track?.keyframes.length ?? 0;
    const animated = count > 0;
    const isSelected = selectedProperty === path;
    return (
      <button
        key={path}
        data-kf-row={path}
        type="button"
        onClick={() => selectProperty(path)}
        aria-pressed={isSelected}
        title={animated ? `${label} — ${count} keyframe${count === 1 ? "" : "s"}` : `${label} — not animated`}
        className={cn(
          "flex items-center gap-1.5 h-7 w-[calc(100%-8px)] mx-1 px-2 rounded-md transition-colors text-left",
          isSelected ? "bg-primary/10 ring-1 ring-inset ring-primary/30" : "hover:bg-white/[0.03]"
        )}
      >
        <Diamond
          className={cn("w-3 h-3 shrink-0", animated ? "text-primary" : "text-muted-foreground/25")}
          fill={animated ? "currentColor" : "none"}
          strokeWidth={1.8}
        />
        <span className={cn("flex-1 min-w-0 truncate text-[11px]", isSelected ? "text-foreground" : "text-white/60")}>
          {label}
        </span>
        {animated ? (
          <span className="text-[9px] tabular-nums text-primary/80 shrink-0">{count}</span>
        ) : (
          <span aria-hidden="true" className="text-[9px] text-muted-foreground/30 shrink-0">—</span>
        )}
      </button>
    );
  };

  return (
    <div
      className="flex flex-col h-full min-h-0 min-w-0 w-full overflow-hidden select-none @container bg-transparent"
      // preventDefault kills native text-selection artifacts on double-click.
      // NOTE: we deliberately do NOT stopPropagation — the dblclick must bubble
      // to ResizablePanelWrapper so double-clicking inside the panel expands it.
      // Interactive dblclick surfaces (lanes = add keyframe, diamonds/stopwatch =
      // remove) opt out via data-no-panel-toggle or their own stopPropagation.
      onDoubleClick={(e) => {
        e.preventDefault();
      }}
    >
      {/* Compact animation navigator header — clip identity + keyframe navigation only.
          Property values are edited in the Inspector, not here. */}
      <div className="flex items-center gap-1 px-2 h-[36px] @[760px]:h-[38px] border-b border-white/[0.06] shrink-0 panel-expand-group" style={{ ["--peg-delay" as string]: "0ms" }}>
        <span
          className="w-[7px] h-[7px] rounded-full shrink-0 ml-1"
          style={{ background: TRACK_LANE_COLORS[activeClip.type] ?? "#353437" }}
          title={activeClip.type}
        />
        <span className="flex-1 min-w-0 truncate pl-1 text-[11px] font-medium tracking-[-0.01em] text-white/85" title={activeClip.name}>
          {activeClip.name}
        </span>
        <button
          type="button"
          onClick={() => jumpKeyframe(-1)}
          disabled={!hasPrevKf}
          title="Previous keyframe"
          aria-label="Previous keyframe"
          className="w-7 h-7 flex items-center justify-center rounded-md text-muted-foreground/70 hover:text-foreground hover:bg-white/[0.05] transition-colors disabled:opacity-25 disabled:pointer-events-none"
        >
          <ChevronLeft className="w-4 h-4" strokeWidth={2} />
        </button>
        <button
          type="button"
          onClick={handleAddKeyframe}
          title={selectedProperty ? "Add keyframe at playhead" : "Add keyframe at playhead (Position X)"}
          aria-label="Add keyframe at playhead"
          className="w-7 h-7 flex items-center justify-center rounded-md text-primary/80 hover:text-primary hover:bg-primary/10 transition-colors"
        >
          <Plus className="w-4 h-4" strokeWidth={2.2} />
        </button>
        <button
          type="button"
          onClick={() => jumpKeyframe(1)}
          disabled={!hasNextKf}
          title="Next keyframe"
          aria-label="Next keyframe"
          className="w-7 h-7 flex items-center justify-center rounded-md text-muted-foreground/70 hover:text-foreground hover:bg-white/[0.05] transition-colors disabled:opacity-25 disabled:pointer-events-none"
        >
          <ChevronRight className="w-4 h-4" strokeWidth={2} />
        </button>
        <button
          type="button"
          onClick={handleDeleteKeyframe}
          title="Delete keyframe"
          aria-label="Delete keyframe"
          className="w-7 h-7 flex items-center justify-center rounded-md text-muted-foreground/70 hover:text-red-400 hover:bg-red-500/10 transition-colors"
        >
          <Trash2 className="w-4 h-4" strokeWidth={1.8} />
        </button>
        <div aria-hidden="true" className="h-4 w-px bg-white/[0.08]" />
        <button
          type="button"
          onClick={() => window.dispatchEvent(new CustomEvent("timeline-keyframe-editor-toggle", { detail: true }))}
          title="Open Keyframe Editor"
          aria-label="Open Keyframe Editor"
          className="w-7 h-7 flex items-center justify-center rounded-md text-muted-foreground/70 hover:text-foreground hover:bg-white/[0.05] transition-colors"
        >
          <PanelBottomOpen className="w-4 h-4" strokeWidth={1.8} />
        </button>
      </div>

      {/* Property workspace â€” fixed proportion so timeline never gets squeezed.
      {/* Compact animation navigator — property selection only; property VALUES are edited in the Inspector */}
      <div ref={rowsScrollRef} className="flex-1 min-h-0 min-w-0 w-full overflow-y-auto no-scrollbar panel-expand-group" style={{ ["--peg-delay" as string]: "32ms" }}>
        <div className="px-3 pt-2 pb-1 flex items-center justify-between shrink-0">
          <span className="text-[9px] uppercase tracking-[0.08em] font-medium text-muted-foreground/50">Animation tracks</span>
          <span className="text-[9px] tabular-nums text-muted-foreground/40">{animatedPaths.size} animated</span>
        </div>

        {/* Motion — always rendered so animation can start here */}
        <div className="pb-1">
          <div className="px-3 pt-1 pb-1 text-[9px] uppercase tracking-[0.08em] font-medium text-muted-foreground/40">Motion</div>
          {MOTION_PROPERTIES.map((prop) => renderNavRow(prop.key, prop.label))}
        </div>

        {GROUP_ORDER.filter((g) => g !== "motion" && g !== "effects" && (grouped.map.get(g)?.length ?? 0) > 0).map((group) => (
          <div key={group} className="pb-1">
            <div className="px-3 pt-1 pb-1 text-[9px] uppercase tracking-[0.08em] font-medium text-muted-foreground/40">{GROUP_LABELS[group]}</div>
            {grouped.map.get(group)!.map((p) => renderNavRow(p.path, p.label))}
          </div>
        ))}

        {/* Effects grouped under each effect instance */}
        {grouped.effectsByEffect.size > 0 && (
          <div className="px-3 pt-1 pb-1 text-[9px] uppercase tracking-[0.08em] font-medium text-muted-foreground/40">Effects</div>
        )}
        {[...grouped.effectsByEffect.entries()].map(([key, props]) => {
          const [name] = key.split("|");
          return (
            <div key={key} className="pb-1">
              <div className="px-3 pt-1 pb-1 text-[9px] font-medium tracking-wide text-white/45 truncate" title={name}>{name}</div>
              {props.map((p) => renderNavRow(p.path, p.label))}
            </div>
          );
        })}

        {animatedPaths.size === 0 && (
          <p className="px-4 pt-3 text-[10px] leading-relaxed text-muted-foreground/50">No keyframes yet. Toggle a stopwatch in the Inspector, or pick a property above and press the plus button.</p>
        )}
      </div>


      {/* Selected keyframe — editable value/interpolation for the shared animation state */}
      <SelectedKeyframeDetail clipId={activeClip.id} clipFromMs={clipFrom} />

      {/* Timeline workspace â€” collapsible header ABOVE buttons, everything below collapses */}
      <div className="flex-1 min-h-0 min-w-0 w-full overflow-hidden border-t border-white/[0.06] flex flex-col panel-expand-group" style={{ ["--peg-delay" as string]: "62ms" }}>
        <button
          type="button"
          onClick={() => setTimelineCollapsed((v) => !v)}
          className="flex items-center gap-1.5 px-2.5 h-7 shrink-0 bg-transparent hover:bg-white/[0.02] border-b border-white/[0.04] text-[10px] tracking-[0.08em] font-medium text-white/30 hover:text-white/55 transition-colors"
          aria-expanded={!timelineCollapsed}
          aria-controls="kf-timeline-collapsible"
        >
          {timelineCollapsed ? <ChevronRight className="w-3 h-3 shrink-0 opacity-60" /> : <ChevronDown className="w-3 h-3 shrink-0 opacity-60" />}
          <span>TIMELINE</span>
        </button>
        {!timelineCollapsed && (
          <>
            <div className="h-[10px] shrink-0" aria-hidden />
            <TimeRuler
              clipId={activeClip.id}
              selectedProperty={selectedProperty}
              clipFromMs={clipFrom}
              clipToMs={clipTo}
              currentTimeMs={playheadTime}
              fps={fps}
              onSeek={handleSeek}
            />
            <ClipBarRow name={activeClip.name} clipType={activeClip.type} />
            <div id="kf-timeline-collapsible" className="flex-1 min-h-0 min-w-0 w-full overflow-hidden overflow-y-auto no-scrollbar mt-1">
          {MOTION_PROPERTIES.filter((p) => animatedPaths.has(p.key)).map((prop) => (
            <LaneRow
              key={prop.key}
              clipId={activeClip.id}
              property={prop.key}
              label={prop.label}
              clipType={activeClip.type}
              clipFromMs={clipFrom}
              clipToMs={clipTo}
              fps={fps}
              currentTimeMs={playheadTime}
              isSelected={selectedProperty === prop.key}
              onSelect={() => selectProperty(prop.key)}
              onSelectKeyframe={(kfId, localTime) => {
                selectProperty(prop.key);
                selectKeyframe({ clipId: activeClip.id, property: prop.key, keyframeId: kfId });
                handleSeek(clipFrom + localTime);
              }}
              onSeek={handleSeek}
            />
          ))}

          {discovered
            .filter((p) => p.group !== "motion")
            .map((p) => (
              <LaneRow
                key={p.path}
                clipId={activeClip.id}
                property={p.path}
                label={
                  p.group === "effects"
                    ? `${p.effectName ?? p.effectId} Â· ${p.label}`
                    : p.label
                }
                clipType={activeClip.type}
                clipFromMs={clipFrom}
                clipToMs={clipTo}
                fps={fps}
                currentTimeMs={playheadTime}
                isSelected={selectedProperty === p.path}
                onSelect={() => selectProperty(p.path)}
                onSelectKeyframe={(kfId, localTime) => {
                  selectProperty(p.path);
                  selectKeyframe({ clipId: activeClip.id, property: p.path, keyframeId: kfId });
                  handleSeek(clipFrom + localTime);
                }}
                onSeek={handleSeek}
              />
            ))}

          {animatedPaths.size === 0 && (
            <div className="flex flex-col items-center justify-center gap-1 py-3 @[760px]:gap-1.5 @[760px]:py-8 px-6 text-center">
              <Diamond className="hidden @[760px]:block w-3 h-3 text-white/15" strokeWidth={1.6} aria-hidden />
              <p className="text-[10px] @[760px]:text-[11px] leading-[1.5] tracking-[-0.01em] text-white/30 max-w-[220px]">
                Enable keyframing on any property <span className="text-[#A78BFA]/70">â—‡</span> to see its lane here.
              </p>
            </div>
          )}
          </div>
            </>
          )}
      </div>
    </div>
  );
};

/* Lane wrapper: label gutter + timeline lane.
 * The gutter carries a color strip matching the clip's timeline color
 * (timeline.tsx getTypeColor) so every keyframe lane visibly belongs to the
 * same purple video / green audio / violet text layer being edited. */
const TRACK_LANE_COLORS: Record<string, string> = {
  video: "#8B6FE8",
  audio: "#54B989",
  text: "#7c5cff",
  caption: "#a3a3a3",
  image: "#7c5cff",
};

/** Clip body colors â€” EXACT copies of timeline.tsx getTypeColor (hex + alpha
 *  expanded from the Tailwind /NN opacity suffixes) so the keyframe panel's
 *  clip bar matches the timeline pixel-for-pixel. */
const TRACK_CLIP_COLORS: Record<string, { bg: string; border: string }> = {
  video: { bg: "rgba(139, 111, 232, 0.85)", border: "#A78BFA" },   // bg-[#8B6FE8]/85 border-[#A78BFA]
  audio: { bg: "rgba(84, 185, 137, 0.7)", border: "#6FD3A4" },     // bg-[#54B989]/70 border-[#6FD3A4]
  text: { bg: "rgba(124, 92, 255, 0.7)", border: "#a18cff" },      // bg-[#7c5cff]/70 border-[#a18cff]
  caption: { bg: "rgba(163, 163, 163, 0.8)", border: "#d4d4d4" },  // bg-[#a3a3a3]/80 border-[#d4d4d4]
  image: { bg: "rgba(124, 92, 255, 0.65)", border: "#cabeff" },    // bg-[#7c5cff]/65 border-[#cabeff]
};
const CLIP_BAR_DEFAULT = { bg: "rgba(53, 52, 55, 0.8)", border: "#4f4538" };

/** Track-group labels for the clip bar's gutter cell. */
const TRACK_GROUP_LABELS: Record<string, string> = {
  video: "Video",
  audio: "Audio",
  text: "Text",
  caption: "Caption",
  image: "Image",
};

/** The selected clip shown as a timeline-style block spanning the full ruler
 *  width (the ruler IS the clip's display range), colored exactly like its
 *  timeline counterpart. The gutter cell carries the layer identity so no
 *  dead space sits left of the block. */
const ClipBarRow: React.FC<{ name: string; clipType: string }> = ({ name, clipType }) => {
  const c = TRACK_CLIP_COLORS[clipType] ?? CLIP_BAR_DEFAULT;
  return (
    <div className="flex items-stretch shrink-0 w-full min-w-0 overflow-hidden h-[18px] pr-1.5">
      <div
        className="shrink-0 border-r border-white/[0.06] flex items-center gap-1.5 px-2.5 overflow-hidden"
        style={{ width: LANE_GUTTER_PX }}
      >
        <span
          className="w-[7px] h-[7px] rounded-full shrink-0"
          style={{ background: TRACK_LANE_COLORS[clipType] ?? "#353437" }}
        />
        <span className="text-[10px] uppercase tracking-[0.08em] font-medium text-white/30 truncate">
          {TRACK_GROUP_LABELS[clipType] ?? "Clip"}
        </span>
      </div>
      <div className="relative flex-1 min-w-0 w-full overflow-hidden py-[2px] flex items-center">
        <div
          className="h-[14px] w-full border flex items-center px-2 overflow-hidden rounded-none"
          style={{ background: c.bg, borderColor: c.border }}
          title={`${name} (${clipType})`}
        >
          <span className="text-[10px] font-[450] tracking-[-0.01em] text-white/90 truncate select-none">
            {name}
          </span>
        </div>
      </div>
    </div>
  );
};

const LaneRow: React.FC<{
  clipId: string;
  property: PropertyId;
  label: string;
  clipType: string;
  clipFromMs: number;
  clipToMs: number;
  fps: number;
  currentTimeMs: number;
  isSelected: boolean;
  onSelect: () => void;
  onSelectKeyframe: (kfId: string, localTimeMs: number) => void;
  onSeek: (timeMs: number) => void;
}> = ({ label, clipType, ...laneProps }) => (
  <div className={cn("flex items-stretch h-[22px] w-full min-w-0 overflow-hidden border-b border-white/[0.025] transition-colors pr-1.5", laneProps.isSelected && "bg-white/[0.025]")}>
    <div className="shrink-0 flex items-center gap-1.5 px-2 border-r border-white/[0.06] overflow-hidden" style={{ width: LANE_GUTTER_PX }}>
      <span
        className="w-1 self-stretch my-[3px] rounded-full shrink-0"
        style={{ background: TRACK_LANE_COLORS[clipType] ?? "#353437" }}
        title={clipType}
      />
      <span
        className={cn(
          "text-[10px] font-[450] truncate transition-colors",
          laneProps.isSelected ? "text-white/65" : "text-white/30"
        )}
        title={label}
      >
        {label}
      </span>
    </div>
    <div className="flex-1 min-w-0 w-full overflow-hidden flex items-center">
      <KeyframeTimelineLane {...laneProps} height={20} />
    </div>
  </div>
);

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Time Ruler
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

const TimeRuler: React.FC<{
  clipId: string;
  selectedProperty: string | null;
  clipFromMs: number;
  clipToMs: number;
  currentTimeMs: number;
  fps: number;
  onSeek: (timeMs: number) => void;
}> = ({ clipId, selectedProperty, clipFromMs, clipToMs, currentTimeMs, fps, onSeek }) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const clipDuration = clipToMs - clipFromMs;
  const [rulerW, setRulerW] = React.useState(320);
  React.useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const e of entries) setRulerW(e.contentRect.width);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Toolbar state â€” shares the same clip-local coordinate as the ruler
  const store = useKeyframeStore();
  const clipTimeMs = currentTimeMs - clipFromMs;
  const kfEps = Math.max(8, 1000 / Math.max(1, fps) / 2);
  const toolbarTrack = selectedProperty ? store.getTrack(clipId, selectedProperty) : null;
  const hasKFs = !!toolbarTrack && toolbarTrack.keyframes.length > 0;
  const keyframeAtPlayhead = toolbarTrack?.keyframes.find((kf) => Math.abs(kf.time - clipTimeMs) <= kfEps) ?? null;
  const hasSelection = !!selectedProperty;
  const currentValue = (() => {
    if (!selectedProperty) return 0;
    try {
      const isMotion = (MOTION_PROPERTIES as { key: string }[]).some((m) => m.key === selectedProperty);
      if (!hasKFs && isMotion) return staticMotionValue(clipId, selectedProperty as PropertyId);
      const v = store.getValue(clipId, selectedProperty, Math.max(0, clipTimeMs));
      return typeof v === "number" ? v : Number(v) || 0;
    } catch { return 0; }
  })();
  const handleToolbarAdd = useCallback(() => {
    if (!selectedProperty) return;
    store.addKeyframe(clipId, selectedProperty, Math.max(0, clipTimeMs), currentValue, "linear");
  }, [clipId, selectedProperty, clipTimeMs, currentValue, store]);
  const handleToolbarDelete = useCallback(() => {
    if (!selectedProperty || !keyframeAtPlayhead) return;
    store.removeKeyframe(clipId, selectedProperty, keyframeAtPlayhead.id);
  }, [clipId, selectedProperty, keyframeAtPlayhead, store]);
  const handleToolbarEnable = useCallback(() => {
    if (!selectedProperty) return;
    if (hasKFs) { handleToolbarAdd(); return; }
    store.addKeyframe(clipId, selectedProperty, Math.max(0, clipTimeMs), currentValue, "linear");
  }, [selectedProperty, hasKFs, handleToolbarAdd, clipId, clipTimeMs, currentValue, store]);

  const seekFromPointer = useCallback(
    (clientX: number) => {
      const container = containerRef.current;
      if (!container || clipDuration <= 0) return;
      const rect = container.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      onSeek(clipFromMs + ratio * clipDuration);
    },
    [clipFromMs, clipDuration, onSeek]
  );

  const handlePointerDown = useCallback(
    (e: React.PointerEvent) => {
      e.preventDefault();
      draggingRef.current = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      seekFromPointer(e.clientX);
    },
    [seekFromPointer]
  );

  const handlePointerMove = useCallback(
    (e: React.PointerEvent) => {
      if (!draggingRef.current) return;
      seekFromPointer(e.clientX);
    },
    [seekFromPointer]
  );

  const endDrag = useCallback((e: React.PointerEvent) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    try { (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId); } catch { /* released */ }
  }, []);

  const ticks = useMemo(() => {
    if (clipDuration <= 0) return [];
    const maxLabels = Math.max(2, Math.floor(rulerW / 38));
    const tickInterval = 500; // fixed 0.5s as requested
    const result: { x: number; label: string }[] = [];
    for (let t = 0; t < clipDuration; t += tickInterval) {
      const x = (t / clipDuration) * 100;
      const sec = (t / 1000).toFixed(1);
      result.push({ x, label: `${sec}s` });
    }
    const lastX = result.length ? result[result.length - 1].x : -1;
    if (result.length === 0 || Math.abs(lastX - 100) > 0.01) {
      const sec = (clipDuration / 1000).toFixed(1);
      result.push({ x: 100, label: `${sec}s` });
    }
    if (result.length >= 2 && Math.abs(result[result.length - 2].x - 100) < 0.01) result.pop();
    // Thin until it fits â€” keep first/last, drop interior to avoid any overlap
    let thinned: { x: number; label: string }[] = result;
    while (thinned.length > maxLabels) {
      const next = thinned.filter((_, idx) => idx === 0 || idx === thinned.length - 1 || idx % 2 === 0);
      if (next.length === thinned.length) break;
      thinned = next;
    }
    // Final guard: initial and final must never overlap â€” ensure min gap (~34px)
    const minGapPct = (34 / Math.max(1, rulerW)) * 100;
    if (thinned.length >= 2) {
      const first = thinned[0];
      const last = thinned[thinned.length - 1];
      // If ruler is so narrow that even first and last would overlap, keep only last (clip end is truth)
      if (last.x - first.x < minGapPct) return [last];
      // If penultimate is too close to last, drop penultimate (preserve clip end)
      if (thinned.length >= 3) {
        const penult = thinned[thinned.length - 2];
        if (last.x - penult.x < minGapPct) thinned.splice(thinned.length - 2, 1);
      }
      // If second is too close to first, drop second
      if (thinned.length >= 3) {
        const second = thinned[1];
        if (second.x - first.x < minGapPct) thinned.splice(1, 1);
      }
    }
    return thinned;
  }, [clipDuration, rulerW]);

  const playheadX = clipDuration > 0 ? ((currentTimeMs - clipFromMs) / clipDuration) * 100 : 0;

  return (
    <div className="flex items-stretch shrink-0 w-full min-w-0 overflow-hidden pr-1.5">
      {/* Gutter holds controls directly under TIMELINE word, gap to ruler preserved */}
      <div
        className="shrink-0 border-r border-white/[0.06] flex items-center justify-start gap-1 pl-2.5 pr-1 h-[18px] bg-[#0A0A0D]/40"
        style={{ width: LANE_GUTTER_PX }}
      >
        <button
          onClick={handleToolbarAdd}
          disabled={!hasSelection}
          title={hasSelection ? "Add keyframe at playhead" : "Select a property first"}
          aria-label="Add keyframe"
          className="w-[15px] h-[15px] @[760px]:w-[16px] @[760px]:h-[16px] rounded-[4px] border flex items-center justify-center transition-colors disabled:opacity-25 disabled:pointer-events-none bg-[#1A1A1F] border-white/[0.07] text-white/60 hover:text-white hover:border-[#A78BFA]/30 hover:bg-[#A78BFA]/10 active:scale-[0.96]"
        >
          <span className="relative flex items-center justify-center">
            <Diamond className="w-[7px] h-[7px] @[760px]:w-[8px] @[760px]:h-[8px]" strokeWidth={1.9} />
            <Plus className="w-[3.5px] h-[3.5px] @[760px]:w-[4px] @[760px]:h-[4px] absolute -right-[2px] -top-[2px] text-[#A78BFA]" strokeWidth={2.5} />
          </span>
        </button>
        <button
          onClick={handleToolbarDelete}
          disabled={!keyframeAtPlayhead}
          title={keyframeAtPlayhead ? "Delete keyframe at playhead" : "No keyframe at playhead"}
          aria-label="Delete keyframe"
          className="w-[15px] h-[15px] @[760px]:w-[16px] @[760px]:h-[16px] rounded-[4px] border flex items-center justify-center transition-colors disabled:opacity-25 disabled:pointer-events-none bg-[#1A1A1F] border-white/[0.07] text-white/45 hover:text-white hover:border-white/[0.12] hover:bg-white/[0.06] active:scale-[0.96]"
        >
          <Trash2 className="w-[8px] h-[8px] @[760px]:w-[9px] @[760px]:h-[9px]" strokeWidth={1.8} />
        </button>
        <button
          onClick={handleToolbarEnable}
          disabled={!hasSelection}
          title={hasKFs ? "Add keyframe (already enabled)" : "Enable keyframing"}
          aria-label="Enable keyframing"
          className="w-[15px] h-[15px] @[760px]:w-[16px] @[760px]:h-[16px] rounded-[4px] border flex items-center justify-center transition-colors disabled:opacity-25 disabled:pointer-events-none bg-[#1A1A1F] border-white/[0.07] text-white/45 hover:text-[#A78BFA] hover:border-[#A78BFA]/30 hover:bg-[#A78BFA]/10 active:scale-[0.96]"
        >
          <Plus className="w-[8px] h-[8px] @[760px]:w-[9px] @[760px]:h-[9px]" strokeWidth={2} />
        </button>
      </div>
      <div
        ref={containerRef}
        data-kf-ruler
        className="relative flex-1 min-w-0 w-full overflow-hidden h-[18px] bg-[#0A0A0D]/60 border-b border-white/[0.06] cursor-pointer touch-none select-none"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
      >
        {ticks.map((tick, i) => {
          const isFirst = i === 0;
          const isLast = i === ticks.length - 1;
          return (
            <div
              key={i}
              className="absolute top-0 bottom-0 flex flex-col items-center"
              style={{ left: `${tick.x}%` }}
            >
              <div className="w-px h-[5px] bg-white/[0.09]" />
              <span
                className="text-[8px] tabular-nums tracking-wide text-white/25 mt-0.5 whitespace-nowrap px-0.5"
                style={isFirst ? { transform: "translateX(0)" } : isLast ? { transform: "translateX(-100%)" } : { transform: "translateX(-50%)" }}
              >
                {tick.label}
              </span>
            </div>
          );
        })}

        <div
          className="absolute top-0 bottom-0 w-px bg-[#EF4444]/90 pointer-events-none"
          style={{ left: `${Math.max(0, Math.min(100, playheadX))}%` }}
        >
          <div className="w-[6px] h-[6px] bg-[#EF4444] rounded-full -translate-x-1/2" />
        </div>
      </div>
    </div>
  );
};

export default KeyframePanel;
