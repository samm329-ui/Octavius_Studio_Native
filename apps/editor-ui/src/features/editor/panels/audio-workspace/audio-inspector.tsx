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
import { resolveRackTarget } from "./rack-target";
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

  const handleRemove = () => {
    if (!target) return;
    if (target.kind === "clip" && contextClip) {
      dispatch(removeEffect(contextClip.id, target.effect.id));
    } else if (target.kind === "range" && contextClip) {
      removeRangeEffect((cmd) => dispatch(cmd), contextClip, target.effect.id);
    } else if (target.kind === "track") {
      removeTrackEffect(target.trackId, target.effect.id);
    }
    store.setSelectedRackEffectId(null);
  };

  const chainTitle = track
    ? `${stripLabel ?? "A"} · ${track.name}`
    : contextClip?.name
      ? contextClip.name
      : "Audio";
  const chainSubtitle = track
    ? "Effect Chain — DSP order"
    : "Effect Chain";

  const tabs: Array<{ id: InspectorTab; label: string; icon: React.ReactNode }> = [
    { id: "effect", label: "Effect", icon: <Zap className="w-3 h-3" /> },
    { id: "clip", label: "Clip", icon: <ClipboardList className="w-3 h-3" /> },
    { id: "channel", label: "Channel", icon: <SlidersHorizontal className="w-3 h-3" /> },
    { id: "project", label: "Project", icon: <Info className="w-3 h-3" /> },
  ];

  return (
    <div className="flex flex-col h-full bg-[#10111C] text-[11px] select-none">
      {/* Effect-chain header (reference "INSPECTOR" bar) */}
      <div className="h-10 flex-none flex items-center gap-2 px-2.5 border-b border-[#292A3B] bg-[#141522]">
        <div className="min-w-0 flex-1">
          <div className="text-[9.5px] font-bold text-foreground/90 truncate leading-tight" title={chainTitle}>
            {chainSubtitle} — {chainTitle}
          </div>
          <div className="text-[6px] text-muted-foreground/55 uppercase tracking-[0.2em] leading-tight">
            {track ? "TRACK insert chain" : contextClip ? "CLIP chain" : "No audio target"}
          </div>
        </div>
        <button
          type="button"
          onClick={() => store.setBrowserTab("effects")}
          title="Add an effect from the browser's Effects tab"
          className="flex-none h-6 px-2 rounded flex items-center gap-1 border border-[#38394D] bg-[#171827] text-[9px] font-semibold text-foreground/85 hover:border-[#A78BFA]/50 hover:text-white"
        >
          <Plus className="w-3 h-3" />
          Add
        </button>
      </div>

      {/* Mode tabs — all existing inspector capabilities, compact */}
      <div className="h-7 flex-none flex items-center gap-0.5 px-1.5 border-b border-white/5 bg-[#0E1015]" role="tablist" aria-label="Inspector modes">
        {tabs.map((t) => (
          <button
            key={t.id}
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={cn(
              "h-5 px-1.5 rounded flex items-center gap-1 text-[7.5px] font-medium transition-colors whitespace-nowrap",
              tab === t.id
                ? "bg-[#A78BFA]/20 text-[#A78BFA]"
                : "text-muted-foreground/70 hover:text-foreground",
            )}
          >
            {t.icon}
            <span className="hidden min-[420px]:inline">{t.label}</span>
          </button>
        ))}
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
              <div className="h-full min-h-[180px] flex flex-col items-center justify-center gap-2 text-center p-4">
                <Zap className="w-6 h-6 text-[#A78BFA]/35" aria-hidden />
                <p className="text-[11px] font-semibold text-foreground/85">No effect selected</p>
                <p className="text-[8.5px] text-muted-foreground/75 max-w-[220px] leading-snug">
                  Click any row in the chain above to edit it here — parameters,
                  presets, bypass and automation for the same instance the console
                  and rack bind.
                </p>
                <button
                  type="button"
                  onClick={() => store.setBrowserTab("effects")}
                  className="mt-0.5 h-6 px-3 rounded border border-[#A78BFA]/40 bg-[#A78BFA]/15 text-[8px] font-bold uppercase tracking-wider text-[#C4B5FD] hover:bg-[#A78BFA]/25"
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
