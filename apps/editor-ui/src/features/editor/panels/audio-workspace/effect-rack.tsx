"use client";

/**
 * effect-rack.tsx — the workspace's insert-chain surface.
 *
 * A compact, uniform horizontal chain, one card per processor, in signal
 * order, three scope sections side by side:
 *   CLIP FX   — the selected audio clip's whole-clip chain
 *   RANGE FX  — effects attached to time-windows of the selected clip
 *   TRACK FX  — the track's post-mix insert chain (Core Console's instances)
 *
 * Cards are 148 px × 54 px and always fully visible: the row scrolls
 * horizontally when a chain grows. Drag-and-drop reorders within a scope
 * (native HTML5 DnD, one undo entry per drop). Clicking a card selects it
 * — its full parameter surface opens in the right Inspector. The rack is a
 * patchbay, never an analyzer or a parameter wall.
 *
 * When empty it shows one compact line and an Add Effect action that routes
 * to the browser's Effects tab. Nothing is rendered for a video-only
 * selection beyond the track chain; the clip/range sections stay hidden,
 * and one line explains why.
 */

import React, { useCallback, useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import { Plus, ListMusic } from "lucide-react";
import { useEngineDispatch } from "../../engine/engine-provider";
import {
  getAudioEffectDef,
  type AudioEffectDef,
} from "../../data/audio-effects";
import type { AppliedEffect } from "../../data/video-effects";
import { toggleEffect, removeEffect } from "../../engine/commands";
import { RackCardShell, type RackScope } from "./rack-card-shell";
import { useAudioEditor } from "./audio-editor-store";
import { useWorkspaceTrack } from "./use-workspace-track";
import {
  getClipRangeEffects,
  removeRangeEffect,
  toggleRangeEffect,
  reorderRangeEffect,
} from "../../engine/range-effects";
import {
  moveTrackEffectTo,
  toggleTrackEffect,
  removeTrackEffect,
} from "../../engine/audio-track-ops";

const fmtWindow = (startMs: number, endMs: number) =>
  `${(startMs / 1000).toFixed(2)}–${(endMs / 1000).toFixed(2)}s`;

/** Scope + id packed for DnD payloads. */
type DragPayload = { scope: RackScope; id: string };

function readDragPayload(e: React.DragEvent): DragPayload | null {
  try {
    const raw = e.dataTransfer.getData("application/x-octavius-rack-card");
    if (!raw) return null;
    const parsed = JSON.parse(raw) as DragPayload;
    if (!parsed || typeof parsed.id !== "string" || !parsed.scope) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function EffectRack({ fill = false }: { fill?: boolean }) {
  const dispatch = useEngineDispatch();
  const { state: audioState, store } = useAudioEditor();
  const [dropTarget, setDropTarget] = useState<string | null>(null);

  const { track, trackId, contextClip, videoOnly } = useWorkspaceTrack();

  const appliedEffects: AppliedEffect[] = useMemo(() => {
    if (!contextClip) return [];
    return (contextClip.appliedEffects ??
      contextClip.details?.appliedEffects ??
      []) as AppliedEffect[];
  }, [contextClip]);

  const clipCards = useMemo(
    () =>
      appliedEffects
        .map((effect) => ({ effect, def: getAudioEffectDef(effect.kind) }))
        .filter((item): item is { effect: AppliedEffect; def: AudioEffectDef } => !!item.def),
    [appliedEffects],
  );

  const rangeEffects = useMemo(() => getClipRangeEffects(contextClip), [contextClip]);
  const rangeCards = useMemo(
    () =>
      rangeEffects
        .map((attachment) => ({ attachment, def: getAudioEffectDef(attachment.kind) }))
        .filter(
          (item): item is { attachment: (typeof rangeEffects)[number]; def: AudioEffectDef } =>
            !!item.def,
        ),
    [rangeEffects],
  );

  const trackFx: AppliedEffect[] = useMemo(
    () => (track?.appliedEffects ?? []) as AppliedEffect[],
    [track],
  );
  const trackCards = useMemo(
    () =>
      trackFx
        .map((effect) => ({ effect, def: getAudioEffectDef(effect.kind) }))
        .filter((item): item is { effect: AppliedEffect; def: AudioEffectDef } => !!item.def),
    [trackFx],
  );

  const reorderClipChainTo = useCallback(
    (effectId: string, targetIndex: number) => {
      if (!contextClip) return;
      const idx = appliedEffects.findIndex((e) => e.id === effectId);
      if (idx < 0) return;
      const to = Math.max(0, Math.min(appliedEffects.length - 1, Math.round(targetIndex)));
      if (to === idx) return;
      const next = [...appliedEffects];
      const [item] = next.splice(idx, 1);
      next.splice(to, 0, item);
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
    },
    [contextClip, appliedEffects, dispatch],
  );

  const scopeCards = (scope: RackScope): Array<{ id: string }> => {
    if (scope === "CLIP") return clipCards.map((c) => ({ id: c.effect.id }));
    if (scope === "RANGE") return rangeCards.map((c) => ({ id: c.attachment.id }));
    return trackCards.map((c) => ({ id: c.effect.id }));
  };

  const moveToIndex = useCallback(
    (scope: RackScope, id: string, targetIndex: number) => {
      if (scope === "TRACK" && trackId) {
        moveTrackEffectTo(trackId, id, targetIndex);
      } else if (scope === "RANGE" && contextClip) {
        reorderRangeEffect((cmd) => dispatch(cmd), contextClip, id, targetIndex);
      } else if (scope === "CLIP") {
        reorderClipChainTo(id, targetIndex);
      }
    },
    // reorderClipChainTo is defined above and stable per render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [trackId, contextClip, dispatch],
  );

  /** DnD wiring for one card: uniform across the three scope sections. */
  const cardDnd = (scope: RackScope, id: string) => {
    const key = `${scope}:${id}`;
    return {
      dragId: key as string | null,
      isDropTarget: dropTarget === key,
      onDragStart: (e: React.DragEvent<HTMLDivElement>) => {
        e.dataTransfer.setData(
          "application/x-octavius-rack-card",
          JSON.stringify({ scope, id } satisfies DragPayload),
        );
        e.dataTransfer.effectAllowed = "move";
      },
      onDragOver: (e: React.DragEvent<HTMLDivElement>) => {
        e.preventDefault();
        e.stopPropagation();
        if (dropTarget !== key) setDropTarget(key);
      },
      onDragLeave: () => setDropTarget((cur) => (cur === key ? null : cur)),
      onDrop: (e: React.DragEvent<HTMLDivElement>) => {
        e.preventDefault();
        e.stopPropagation();
        setDropTarget(null);
        const payload = readDragPayload(e);
        if (!payload || payload.scope !== scope) return; // cross-scope drops refused
        const targetIndex = scopeCards(scope).findIndex((c) => c.id === id);
        if (targetIndex < 0) return;
        moveToIndex(scope, payload.id, targetIndex);
      },
    };
  };

  const counts = {
    clip: clipCards.length,
    range: rangeCards.length,
    track: trackCards.length,
  };
  const targetLabel = contextClip?.name || track?.name || "no target";
  const insertTotal = counts.clip + counts.range + counts.track;

  const sectionLabel = (text: string, count: number, tone: string) => (
    <div
      className="flex-none w-7 flex flex-col items-center justify-center gap-0.5 border-r border-white/5 select-none"
      aria-hidden
    >
      <span
        className={`text-[7px] font-black uppercase tracking-[0.22em] ${tone}`}
        style={{ writingMode: "vertical-rl", transform: "rotate(180deg)" }}
      >
        {text}
      </span>
      <span className="text-[7px] font-mono text-muted-foreground/50 tabular-nums">{count}</span>
    </div>
  );

  const divider = <div className="flex-none w-px self-stretch my-1.5 bg-white/8" aria-hidden />;

  return (
    <div
      className={cn(
        "flex flex-col border-t border-border/40 bg-[#0E1015] select-none",
        fill ? "h-full min-h-0 border-t-0" : "flex-none h-[84px]",
      )}
      role="region"
      aria-label="Insert chain"
    >
      {/* Header — scope counts + add */}
      <div className="h-[22px] flex-none flex items-center gap-2 px-2 border-b border-white/5">
        <span className="text-[8px] font-bold uppercase tracking-[0.22em] text-[#A78BFA]">
          Insert Chain
        </span>
        <span className="text-[8px] text-muted-foreground/60 truncate max-w-[180px]" title={targetLabel}>
          {targetLabel}
        </span>
        <span className="hidden sm:inline text-[7px] font-mono text-muted-foreground/45 tabular-nums">
          {counts.clip} clip · {counts.range} range · {counts.track} track
        </span>
        <div className="flex-1" />
        <span className="hidden lg:inline text-[7px] text-muted-foreground/45">
          signal order left → right · drag to reorder
        </span>
        <button
          type="button"
          onClick={() => store.setBrowserTab("effects")}
          title="Add an effect from the browser's Effects tab"
          className="flex items-center gap-1 h-4 px-1.5 rounded-sm border border-[#A78BFA]/35 bg-[#A78BFA]/10 text-[7px] font-bold uppercase tracking-wider text-[#C4B5FD] hover:bg-[#A78BFA]/20"
        >
          <Plus className="w-2.5 h-2.5" />
          Add
        </button>
      </div>

      {/* Chain row */}
      {insertTotal === 0 ? (
        <div className="flex-1 flex items-center gap-2.5 px-3 min-w-0">
          <ListMusic className="w-4 h-4 text-[#A78BFA]/35 flex-none" aria-hidden />
          <p className="text-[9px] text-muted-foreground/75 truncate">
            No effects inserted.{" "}
            {videoOnly ? (
              <span className="text-amber-400/80">Selected clip has no audio component — pick an audio clip or edit the track chain.</span>
            ) : (
              <>Add one from the browser — <span className="text-[#A78BFA]">Clip</span> (whole clip) · <span className="text-[#A78BFA]">Range</span> (selection) · <span className="text-violet-300">Track</span> (post-mix chain).</>
            )}
          </p>
          <button
            type="button"
            onClick={() => store.setBrowserTab("effects")}
            className="flex-none h-5 px-2 rounded-sm border border-[#A78BFA]/40 bg-[#A78BFA]/15 text-[8px] font-semibold text-[#C4B5FD] hover:bg-[#A78BFA]/25"
          >
            Add Effect
          </button>
        </div>
      ) : (
        <div className="flex-1 min-h-0 flex items-stretch overflow-x-auto overflow-y-hidden custom-scrollbar">
          {clipCards.length > 0 && sectionLabel("Clip", clipCards.length, "text-muted-foreground/70")}
          {clipCards.map(({ effect, def }, idx) => (
            <div key={effect.id} className="flex-none flex items-center pl-1">
              <RackCardShell
                order={idx + 1}
                scope="CLIP"
                name={def.name}
                description={def.description}
                selected={audioState.selectedRackEffectId === effect.id}
                bypassed={effect.enabled === false}
                {...cardDnd("CLIP", effect.id)}
                onSelect={() =>
                  store.setSelectedRackEffectId(
                    audioState.selectedRackEffectId === effect.id ? null : effect.id,
                  )
                }
                onToggleBypass={() =>
                  contextClip &&
                  dispatch(toggleEffect(contextClip.id, effect.id, effect.enabled === false))
                }
                onRemove={() => {
                  if (!contextClip) return;
                  dispatch(removeEffect(contextClip.id, effect.id));
                  if (audioState.selectedRackEffectId === effect.id) store.setSelectedRackEffectId(null);
                }}
              />
            </div>
          ))}

          {clipCards.length > 0 && rangeCards.length > 0 && divider}
          {rangeCards.length > 0 && sectionLabel("Range", rangeCards.length, "text-[#7DD3FC]/80")}
          {rangeCards.map(({ attachment, def }, idx) => (
            <div key={attachment.id} className="flex-none flex items-center pl-1">
              <RackCardShell
                order={idx + 1}
                scope="RANGE"
                scopeDetail={fmtWindow(attachment.startMs, attachment.endMs)}
                spectralHint={
                  attachment.spectralLowHz != null
                    ? `${Math.round(attachment.spectralLowHz)}–${Math.round(attachment.spectralHighHz ?? 0)}`
                    : undefined
                }
                name={def.name}
                description={def.description}
                selected={audioState.selectedRackEffectId === `range:${attachment.id}`}
                bypassed={!attachment.enabled}
                {...cardDnd("RANGE", attachment.id)}
                onSelect={() =>
                  store.setSelectedRackEffectId(
                    audioState.selectedRackEffectId === `range:${attachment.id}`
                      ? null
                      : `range:${attachment.id}`,
                  )
                }
                onToggleBypass={() => contextClip && toggleRangeEffect((cmd) => dispatch(cmd), contextClip, attachment.id)}
                onRemove={() => {
                  if (!contextClip) return;
                  removeRangeEffect((cmd) => dispatch(cmd), contextClip, attachment.id);
                  if (audioState.selectedRackEffectId === `range:${attachment.id}`) {
                    store.setSelectedRackEffectId(null);
                  }
                }}
              />
            </div>
          ))}

          {(clipCards.length > 0 || rangeCards.length > 0) && trackCards.length > 0 && divider}
          {trackCards.length > 0 && sectionLabel("Track", trackCards.length, "text-violet-300/85")}
          {trackCards.map(({ effect, def }, idx) => (
            <div key={effect.id} className="flex-none flex items-center pl-1">
              <RackCardShell
                order={idx + 1}
                scope="TRACK"
                name={def.name}
                description={def.description}
                selected={audioState.selectedRackEffectId === effect.id}
                bypassed={!effect.enabled}
                {...cardDnd("TRACK", effect.id)}
                onSelect={() =>
                  store.setSelectedRackEffectId(
                    audioState.selectedRackEffectId === effect.id ? null : effect.id,
                  )
                }
                onToggleBypass={() => trackId && toggleTrackEffect(trackId, effect.id, !(effect.enabled !== false))}
                onRemove={() => {
                  if (!trackId) return;
                  removeTrackEffect(trackId, effect.id);
                  if (audioState.selectedRackEffectId === effect.id) store.setSelectedRackEffectId(null);
                }}
              />
            </div>
          ))}
          <div className="flex-none w-2 h-full" aria-hidden />
        </div>
      )}
    </div>
  );
}
