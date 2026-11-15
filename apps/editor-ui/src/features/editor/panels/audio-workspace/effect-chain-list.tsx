"use client";

/**
 * effect-chain-list.tsx — the inspector's Applied Effect Chain.
 *
 * Numbered rows in ACTUAL DSP order for the selected scope (CLIP / RANGE /
 * TRACK). Each row: order number, drag grip, effect name, bypass toggle.
 * Clicking a row selects the effect — its full parameter surface renders
 * below in the detail pane. Reorder = native HTML5 drag (one undo entry
 * per drop). Processing order shown == processing order executed.
 *
 * Sections render only when they contain effects; an empty workspace state
 * is a single compact line, never a blank page.
 */

import React, { useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import { ChevronRight, GripVertical, Plus } from "lucide-react";
import {
  useEngineDispatch,
} from "../../engine/engine-provider";
import type { AppliedEffect } from "../../data/video-effects";
import {
  getAudioEffectDef,
  type AudioEffectDef,
} from "../../data/audio-effects";
import { toggleEffect, removeEffect } from "../../engine/commands";
import {
  getClipRangeEffects,
  toggleRangeEffect,
  reorderRangeEffect,
  removeRangeEffect,
} from "../../engine/range-effects";
import {
  moveTrackEffectTo,
  toggleTrackEffect,
  removeTrackEffect,
} from "../../engine/audio-track-ops";
import { useAudioEditor } from "./audio-editor-store";
import type { Clip, Track } from "../../engine/engine-core";

const SCOPE_LABEL = {
  CLIP: "Clip FX",
  RANGE: "Range FX",
  TRACK: "Track FX",
} as const;
type ChainScope = keyof typeof SCOPE_LABEL;

const SCOPE_TONE: Record<ChainScope, string> = {
  CLIP: "text-muted-foreground/70",
  RANGE: "text-[#7DD3FC]/85",
  TRACK: "text-violet-300/85",
};

type Row = {
  scope: ChainScope;
  id: string;
  order: number;
  name: string;
  description?: string;
  enabled: boolean;
  windowLabel?: string;
};

export function EffectChainList({
  track,
  contextClip,
}: {
  track: Track | null;
  contextClip: Clip | null;
}) {
  const dispatch = useEngineDispatch();
  const { state: audioState, store } = useAudioEditor();
  const [dropTarget, setDropTarget] = useState<string | null>(null);

  const trackId = track?.id ?? null;

  const appliedEffects: AppliedEffect[] = useMemo(() => {
    if (!contextClip) return [];
    return (contextClip.appliedEffects ??
      (contextClip.details as { appliedEffects?: AppliedEffect[] } | undefined)?.appliedEffects ??
      []) as AppliedEffect[];
  }, [contextClip]);

  const clipRows: Row[] = useMemo(
    () =>
      appliedEffects
        .map((effect, i) => ({
          scope: "CLIP" as const,
          id: effect.id,
          order: i + 1,
          name: getAudioEffectDef(effect.kind)?.name ?? effect.kind,
          description: getAudioEffectDef(effect.kind)?.description,
          enabled: effect.enabled !== false,
        })),
    [appliedEffects],
  );

  const rangeRows: Row[] = useMemo(() => {
    if (!contextClip) return [];
    return getClipRangeEffects(contextClip).map((att, i) => {
      const def: AudioEffectDef | undefined = getAudioEffectDef(att.kind);
      return {
        scope: "RANGE" as const,
        id: `range:${att.id}`,
        order: i + 1,
        name: def?.name ?? att.kind,
        description: def?.description,
        enabled: att.enabled,
        windowLabel: `${(att.startMs / 1000).toFixed(2)}–${(att.endMs / 1000).toFixed(2)}s`,
      };
    });
  }, [contextClip]);

  const trackRows: Row[] = useMemo(
    () =>
      ((track?.appliedEffects ?? []) as AppliedEffect[]).map((effect, i) => ({
        scope: "TRACK" as const,
        id: effect.id,
        order: i + 1,
        name: getAudioEffectDef(effect.kind)?.name ?? effect.kind,
        description: getAudioEffectDef(effect.kind)?.description,
        enabled: effect.enabled !== false,
      })),
    [track],
  );

  const sections: Array<{ scope: ChainScope; rows: Row[] }> = [
    { scope: "CLIP" as ChainScope, rows: clipRows },
    { scope: "RANGE" as ChainScope, rows: rangeRows },
    { scope: "TRACK" as ChainScope, rows: trackRows },
  ].filter((s) => s.rows.length > 0);

  const toggleRow = (row: Row) => {
    if (row.scope === "CLIP" && contextClip) {
      dispatch(toggleEffect(contextClip.id, row.id, !row.enabled));
      return;
    }
    if (row.scope === "RANGE") {
      if (!contextClip) return;
      toggleRangeEffect((cmd) => dispatch(cmd), contextClip, row.id.replace(/^range:/, ""));
      return;
    }
    if (row.scope === "TRACK" && trackId) {
      toggleTrackEffect(trackId, row.id, !row.enabled);
    }
  };

  const removeRow = (row: Row) => {
    if (row.scope === "CLIP" && contextClip) {
      dispatch(removeEffect(contextClip.id, row.id));
      if (audioState.selectedRackEffectId === row.id) store.setSelectedRackEffectId(null);
      return;
    }
    if (row.scope === "RANGE" && contextClip) {
      const attId = row.id.replace(/^range:/, "");
      removeRangeEffect((cmd) => dispatch(cmd), contextClip, attId);
      if (audioState.selectedRackEffectId === row.id) store.setSelectedRackEffectId(null);
      return;
    }
    if (row.scope === "TRACK" && trackId) {
      removeTrackEffect(trackId, row.id);
      if (audioState.selectedRackEffectId === row.id) store.setSelectedRackEffectId(null);
    }
  };

  const moveRowTo = (scope: ChainScope, id: string, targetIndex: number) => {
    if (scope === "CLIP" && contextClip) {
      // Absolute reorder of the DISPLAYED (audio) chain while leaving any
      // interleaved non-audio effects in their raw slots. Single undo entry.
      const displayedIds = clipRows.map((r) => r.id);
      const fromIdx = displayedIds.indexOf(id);
      if (fromIdx < 0) return;
      const toIdx = Math.max(0, Math.min(displayedIds.length - 1, Math.round(targetIndex)));
      if (toIdx === fromIdx) return;
      const reordered = [...displayedIds];
      const [moved] = reordered.splice(fromIdx, 1);
      reordered.splice(toIdx, 0, moved);
      const byId = new Map(appliedEffects.map((e) => [e.id, e]));
      const queue = [...reordered];
      const displayedSet = new Set(displayedIds);
      const next = appliedEffects.map((e) =>
        displayedSet.has(e.id) ? (byId.get(queue.shift()!) as AppliedEffect) : e,
      );
      dispatch({
        type: "UPDATE_CLIP",
        payload: {
          clipId: contextClip.id,
          appliedEffects: next.map((e) => ({
            id: e.id,
            kind: e.kind,
            params: e.params ?? {},
            enabled: e.enabled !== false,
          })),
        },
      });
      return;
    }
    if (scope === "RANGE" && contextClip) {
      reorderRangeEffect((cmd) => dispatch(cmd), contextClip, id.replace(/^range:/, ""), targetIndex);
      return;
    }
    if (scope === "TRACK" && trackId) {
      moveTrackEffectTo(trackId, id, targetIndex);
    }
  };

  const scopeRowIds = (scope: ChainScope): string[] =>
    sections.find((s) => s.scope === scope)?.rows.map((r) => r.id) ?? [];

  const total = sections.reduce((n, s) => n + s.rows.length, 0);

  if (total === 0) {
    return (
      <div className="flex items-center gap-2 px-2 py-2 text-[8px] text-muted-foreground/70 border-b border-white/5">
        <span className="text-muted-foreground/45">0 effects</span>
        <span className="truncate">Insert one from the browser — Clip, Range or Track scope.</span>
        <button
          type="button"
          onClick={() => store.setBrowserTab("effects")}
          className="ml-auto flex-none h-5 px-1.5 rounded-sm border border-[#A78BFA]/40 bg-[#A78BFA]/15 text-[7px] font-bold uppercase tracking-wider text-[#C4B5FD] hover:bg-[#A78BFA]/25"
        >
          Add
        </button>
      </div>
    );
  }

  return (
    <div className="flex-none border-b border-white/5 select-none" role="list" aria-label="Effect chain, in DSP order">
      {sections.map(({ scope, rows }) => (
        <div key={scope}>
          <div className="flex items-center gap-1.5 h-4 px-2 bg-white/[0.03] text-[6px] font-black uppercase tracking-[0.22em] text-muted-foreground/55">
            <span className={SCOPE_TONE[scope]}>{SCOPE_LABEL[scope]}</span>
            <span className="font-mono tabular-nums">{rows.length}</span>
            <span className="font-normal normal-case tracking-normal text-muted-foreground/35 ml-auto">DSP order</span>
          </div>
          {rows.map((row) => {
            const selected = audioState.selectedRackEffectId === row.id;
            const key = `${scope}:${row.id}`;
            return (
              <div
                key={row.id}
                role="listitem"
                aria-selected={selected}
                draggable
                onDragStart={(e) => {
                  e.dataTransfer.setData("application/x-octavius-rack-card", JSON.stringify({ scope, id: row.id }));
                  e.dataTransfer.effectAllowed = "move";
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  if (dropTarget !== key) setDropTarget(key);
                }}
                onDragLeave={() => setDropTarget((cur) => (cur === key ? null : cur))}
                onDrop={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  setDropTarget(null);
                  let payload: { scope: ChainScope; id: string } | null = null;
                  try {
                    payload = JSON.parse(e.dataTransfer.getData("application/x-octavius-rack-card"));
                  } catch {
                    payload = null;
                  }
                  if (!payload || payload.scope !== scope) return; // cross-scope refused
                  const targetIndex = scopeRowIds(scope).indexOf(row.id);
                  if (targetIndex < 0) return;
                  moveRowTo(scope, payload.id, targetIndex);
                }}
                onClick={() => store.setSelectedRackEffectId(selected ? null : row.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    store.setSelectedRackEffectId(selected ? null : row.id);
                  }
                }}
                title={row.description ? `${row.description}\nDrag to reorder` : "Drag to reorder"}
                tabIndex={0}
                className={cn(
                  "group flex items-center gap-1 h-[30px] pl-1.5 pr-1 border-b border-white/4 cursor-pointer outline-none transition-colors",
                  selected
                    ? "bg-[#2A1A44] ring-1 ring-inset ring-[#A78BFA]/50"
                    : dropTarget === key
                      ? "bg-violet-400/10"
                      : "hover:bg-white/[0.04]",
                  !row.enabled && "opacity-55",
                )}
              >
                <span className="w-5 flex-none text-[7px] font-mono tabular-nums text-muted-foreground/50">
                  {String(row.order).padStart(2, "0")}
                </span>
                <GripVertical className="w-3.5 h-3.5 flex-none text-muted-foreground/30 group-hover:text-muted-foreground/60" aria-hidden />
                <span className="flex-1 min-w-0 text-[9px] font-medium text-foreground/90 truncate">
                  {row.name}
                  {row.windowLabel && (
                    <span className="ml-1 text-[6.5px] font-mono text-[#7DD3FC]/80">{row.windowLabel}</span>
                  )}
                </span>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    toggleRow(row);
                  }}
                  title={row.enabled ? "Bypass" : "Enable"}
                  aria-pressed={!row.enabled}
                  className={cn(
                    "flex-none h-4 px-1 rounded-sm border text-[6px] font-bold uppercase tracking-wider",
                    row.enabled
                      ? "border-violet-400/40 text-violet-300"
                      : "border-amber-400/30 text-amber-400/85",
                  )}
                >
                  {row.enabled ? "On" : "Off"}
                </button>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    removeRow(row);
                  }}
                  title="Remove from chain"
                  className="flex-none w-4 h-4 rounded-sm text-muted-foreground/45 hover:text-red-400 hover:bg-white/5 flex items-center justify-center opacity-0 group-hover:opacity-100 focus:opacity-100"
                >
                  <span aria-hidden className="text-[9px]">✕</span>
                </button>
                <ChevronRight className="w-3 h-3 flex-none text-muted-foreground/35" aria-hidden />
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}
