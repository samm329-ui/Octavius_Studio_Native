"use client";

/**
 * audio-inspector.tsx — right inspector for the Audio Workspace.
 *
 * Reference structure: an "Effect Chain — A1 · Voice Over" header (with
 * Add) and the header's rows are the shared chain list — numbered, DSP
 * order, bypass, drag to reorder. The detail below binds the SAME effect
 * instances as the rack and the console (resolveRackTarget →
 * EffectInspector). Four mode tabs keep every existing capability:
 *   Effect  — Applied Effect Chain (top) + Selected Effect Parameters (below)
 *   Clip    — audio component of the selected clip (video-only ⇒ no fake)
 *   Channel — the selected track's channel state (slot model + M/S/lock)
 *   Project — session facts (sample rate, fps, master, solo/mute)
 *
 * Meter footer: post-master mix, always visible.
 */

import React, { useEffect, useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import {
  Zap,
  ClipboardList,
  SlidersHorizontal,
  Plus,
  Info,
} from "lucide-react";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectSelection, selectAllClips } from "../../engine/selectors";
import { removeEffect } from "../../engine/commands";
import { removeRangeEffect } from "../../engine/range-effects";
import { removeTrackEffect } from "../../engine/audio-track-ops";
import { ChannelStrip } from "./channel-strip";
import { ProjectInspector } from "./inspector-project-tab";
import { useAudioEditor } from "./audio-editor-store";
import { useWorkspaceTrack, useOrderedAudioTracks } from "./use-workspace-track";
import { resolveRackTarget, orderedRackRows, nextSelectionAfterRemoval } from "./rack-target";
import { EffectChainList } from "./effect-chain-list";
import { MeterFooter } from "./inspector-meter-footer";
import { EffectInspector, type InspectorEffectTarget } from "./inspector-effect-tab";
import { ClipInspector } from "./inspector-clip-tab";

type InspectorTab = "effect" | "clip" | "channel" | "project";

export function AudioInspector() {
  const dispatch = useEngineDispatch();
  const { state: audioState, store } = useAudioEditor();
  const [tab, setTab] = useState<InspectorTab>("effect");

  const rawClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);
  const clip =
    rawClip ??
    (selection.length > 0 ? allClips.find((c) => c.id === selection[0]) ?? null : null);

  const { track, trackId, contextClip } = useWorkspaceTrack();
  const audioTracks = useOrderedAudioTracks();
  const stripIndex = trackId ? audioTracks.findIndex((t) => t.id === trackId) : -1;
  const stripLabel = stripIndex >= 0 ? `A${stripIndex + 1}` : null;

  // Auto-follow rack selection (never locks the user out of other tabs).
  const selectedRackId = audioState.selectedRackEffectId;
  useEffect(() => {
    if (selectedRackId) setTab("effect");
  }, [selectedRackId]);

  // The rack/chain selection, resolved across all three scopes.
  const target: InspectorEffectTarget | null = useMemo(() => {
    const resolved = resolveRackTarget(selectedRackId, { track, contextClip });
    if (!resolved) return null;
    if (resolved.kind === "range") return { kind: "range", effect: resolved.attachment };
    if (resolved.kind === "track") return { kind: "track", effect: resolved.effect, trackId: resolved.trackId };
    return { kind: "clip", effect: resolved.effect };
  }, [selectedRackId, track, contextClip]);

  // Ordered rows of everything the chain shows (CLIP → RANGE → TRACK, DSP
  // order) — the single source for selection fallbacks.
  const rackRows = useMemo(() => orderedRackRows(track, contextClip), [track, contextClip]);
  const rackRowsKey = rackRows.join("|");

  // Selection lifecycle: with at least one effect in the chain there is
  // always a valid selection (rule 1). A stale id (deleted effect) resolves
  // to the first row as a backstop — removal sites select the NEXT row.
  // Switching context re-resolves the same id against the new scope.
  useEffect(() => {
    if (rackRows.length === 0) {
      if (selectedRackId) store.setSelectedRackEffectId(null);
      return;
    }
    if (!selectedRackId || !rackRows.includes(selectedRackId)) {
      store.setSelectedRackEffectId(rackRows[0]);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rackRowsKey, selectedRackId]);

  const handleRemove = () => {
    if (!target) return;
    const removedId =
      target.kind === "range" ? `range:${target.effect.id}` : target.effect.id;
    const next = nextSelectionAfterRemoval(rackRows, removedId);
    if (target.kind === "clip" && contextClip) {
      dispatch(removeEffect(contextClip.id, target.effect.id));
    } else if (target.kind === "range" && contextClip) {
      removeRangeEffect((cmd) => dispatch(cmd), contextClip, target.effect.id);
    } else if (target.kind === "track") {
      removeTrackEffect(target.trackId, target.effect.id);
    }
    store.setSelectedRackEffectId(next);
  };

  const chainTitle = track
    ? `${stripLabel ?? "A"} · ${track.name}`
    : contextClip?.name
      ? contextClip.name
      : "Audio";

  const tabs: Array<{ id: InspectorTab; label: string; icon: React.ReactNode }> = [
    { id: "effect", label: "Effect", icon: <Zap className="w-3 h-3" /> },
    { id: "clip", label: "Clip", icon: <ClipboardList className="w-3 h-3" /> },
    { id: "channel", label: "Channel", icon: <SlidersHorizontal className="w-3 h-3" /> },
    { id: "project", label: "Project", icon: <Info className="w-3 h-3" /> },
  ];

  return (
    <div className="flex flex-col h-full bg-[#151720] text-[11px] select-none">
      {/* Effect-chain header */}
      <div className="h-11 flex-none flex items-center gap-2 px-3 border-b border-[#20222D] bg-[#151720]">
        <div className="min-w-0 flex-1">
          <div className="text-[11px] font-medium text-[#E7E8EF] truncate leading-tight" title={chainTitle}>
            {track ? `Effect Chain — ${chainTitle}` : contextClip ? `Effect Chain — ${chainTitle}` : "Effect Chain"}
          </div>
          <div className="text-[8px] text-[#5C606E] leading-tight mt-0.5">
            {track ? "Track insert chain · DSP order" : contextClip ? "Clip chain · DSP order" : "No audio target selected"}
          </div>
        </div>
        <button
          type="button"
          onClick={() => store.setBrowserTab("effects")}
          title="Add an effect from the browser's Effects tab"
          className="flex-none h-7 px-2.5 rounded-md flex items-center gap-1 bg-[#1B1E28] border border-[#292C37] text-[10px] font-medium text-[#E7E8EF] hover:border-[rgba(167,139,250,0.45)] hover:text-white transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          <Plus className="w-3.5 h-3.5" strokeWidth={1.75} />
          Add
        </button>
      </div>

      {/* Mode tabs — compact, bottom-border active */}
      <div className="h-9 flex-none flex items-stretch gap-0.5 px-1.5 border-b border-[#20222D] bg-[#14151D]" role="tablist" aria-label="Inspector modes">
        {tabs.map((t) => {
          const active = tab === t.id;
          return (
            <button
              key={t.id}
              role="tab"
              aria-selected={active}
              onClick={() => setTab(t.id)}
              className={cn(
                "relative h-full px-2.5 flex items-center gap-1.5 text-[10px] font-medium transition-colors whitespace-nowrap outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-[#A78BFA]/60",
                active ? "text-[#E7E8EF]" : "text-[#858A99] hover:text-[#C9CBD4]",
              )}
            >
              {t.icon}
              <span className="hidden min-[420px]:inline">{t.label}</span>
              {active && (
                <span aria-hidden className="absolute left-2 right-2 bottom-0 h-[2px] rounded-t-full bg-[#A78BFA]" />
              )}
            </button>
          );
        })}
      </div>

      {/* Body */}
      {tab === "effect" && (
        <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
          {/* Applied Effect Chain — numbered, DSP order */}
          <EffectChainList track={track} contextClip={contextClip} />
          {/* Selected Effect Parameters */}
          <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar p-2">
            {target ? (
              <EffectInspector
                clip={contextClip}
                target={target}
                dispatch={dispatch}
                onRemove={handleRemove}
              />
            ) : (
              <div className="h-full min-h-[160px] flex flex-col items-start justify-center gap-1.5 p-3 rounded-md border border-[#20222D] bg-[#14151D]">
                <p className="text-[10px] font-medium text-[#E7E8EF]">No processor selected</p>
                <p className="text-[9px] text-[#858A99] leading-snug">
                  Select a row in the chain above to edit parameters, presets, bypass and
                  automation — the same instance the console and rack bind to.
                </p>
                <button
                  type="button"
                  onClick={() => store.setBrowserTab("effects")}
                  className="mt-1 h-7 px-3 rounded-md bg-[rgba(167,139,250,0.16)] border border-[rgba(167,139,250,0.35)] text-[10px] font-medium text-[#C4B5FD] hover:bg-[rgba(167,139,250,0.24)] transition-colors"
                >
                  Add Effect
                </button>
              </div>
            )}
          </div>
        </div>
      )}
      {tab === "clip" && (
        <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar">
          <ClipInspector clip={clip} dispatch={dispatch} />
        </div>
      )}
      {tab === "channel" && (
        <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar">
          <ChannelStrip />
        </div>
      )}
      {tab === "project" && (
        <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar">
          <ProjectInspector />
        </div>
      )}

      <MeterFooter clipId={contextClip?.id ?? null} />
    </div>
  );
}
