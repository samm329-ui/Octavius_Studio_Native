"use client";

/**
 * audio-browser.tsx — left browser for the Audio Editing Workspace.
 *
 * Tabs: Media | Effects | Presets | Tools | Favorites.
 * The scope selector (Clip / Range / Track) decides where an effect lands:
 *   Clip  → the selected clip, whole-clip chain
 *   Range → only the selected time-range of the selected clip (non-destructive)
 *   Track → the track's insert chain (post-mix, shared with the Core Console)
 *
 * Favorites are pinned effect kinds (persisted locally) — quick insertion,
 * never a second effect library.
 */

import React, { useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import { Search, Sliders, Volume2, Activity, Music, ChevronDown, ChevronRight, AudioWaveform } from "lucide-react";
import { MediaTab } from "./audio-browser-media";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectSelection, selectAllClips } from "../../engine/selectors";
import { applyEffect, updateEffectParams, setTrackEffects } from "../../engine/commands";
import { nanoid } from "../../engine/engine-core/types";

import {
  getAvailableChainableAudioEffects,
  defaultAudioParams,
  type AudioEffectDef,
  type AudioEffectCategory,
} from "../../data/audio-effects";
import { AUDIO_PRESETS } from "../../data/audio-presets";
import type { AppliedEffect } from "../../data/video-effects";
import { engineStore } from "../../engine/engine-core";
import AutoCutSilencePanel from "../../timeline/auto-cut-silence-panel";
import { useAudioEditor, type AudioBrowserTab } from "./audio-editor-store";
import { applyEffectToRange, getRangeContext } from "../../engine/audio-range-ops";
import { isAudioClip, useWorkspaceTrack } from "./use-workspace-track";
import { EffectRow, FavoritesEmptyState } from "./audio-browser-effects";
import { showEditorNotice } from "../../editor-notice";

type BrowserTab = AudioBrowserTab;

type Scope = "clip" | "range" | "track";

const BROWSER_TABS: Array<{ id: BrowserTab; label: string; title?: string }> = [
  { id: "media", label: "Media" },
  { id: "effects", label: "Effects" },
  { id: "presets", label: "Presets" },
  { id: "tools", label: "Audio Tools", title: "One-click processing utilities" },
  { id: "favorites", label: "Favorites", title: "Pinned effects (quick insert)" },
];

const CATEGORY_LABELS: Record<AudioEffectCategory, string> = {
  volume: "Volume & Gain",
  eq: "EQ & Filters",
  dynamics: "Dynamics",
  cleanup: "Cleanup & Repair",
  spatial: "Spatial & Stereo",
  "time-pitch": "Time & Pitch",
  creative: "Creative",
  analysis: "Analysis",
};
const CATEGORY_ORDER: AudioEffectCategory[] = [
  "volume",
  "eq",
  "dynamics",
  "cleanup",
  "spatial",
  "time-pitch",
  "creative",
  "analysis",
];

const TOOLS: Array<{
  label: string;
  kind?: string;
  icon: React.ComponentType<{ className?: string }>;
}> = [
  { label: "Auto Gain", kind: "normalize", icon: Sliders },
  { label: "De-Esser", kind: "de-esser", icon: Activity },
  { label: "Hum Remover", kind: "de-hum", icon: Activity },
  { label: "Noise Reduction", kind: "noise-reduction", icon: Activity },
  { label: "Voice Cleaner", kind: "speech-focus", icon: AudioWaveform },
  { label: "Clip Repair", kind: "de-click", icon: Activity },
  { label: "Match Loudness", kind: "loudness-normalize", icon: Volume2 },
  { label: "Silence Detect", icon: Music },
];

export function AudioBrowser() {
  const dispatch = useEngineDispatch();
  const activeClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);
  const { state: audioState, store: audioStore } = useAudioEditor();
  const tab = audioState.browserTab;
  const setTab = (t: BrowserTab) => audioStore.setBrowserTab(t);
  const [searchQuery, setSearchQuery] = useState("");
  const [collapsedCategories, setCollapsedCategories] = useState<Set<string>>(() => new Set());
  const [silencePanelOpen, setSilencePanelOpen] = useState(false);

  const clip =
    activeClip ??
    (selection.length > 0 ? allClips.find((c) => c.id === selection[0]) ?? null : null);
  const clipId = clip?.id ?? null;
  const audioClipSelected = isAudioClip(clip);
  const { trackId } = useWorkspaceTrack();
  const scope: Scope = audioState.applyScope;
  const setScope = (s: Scope) => audioStore.setApplyScope(s);


  const availableEffects = useMemo(() => getAvailableChainableAudioEffects(), []);

  const filteredEffects = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return availableEffects;
    return availableEffects.filter(
      (d) => d.name.toLowerCase().includes(q) || d.category.toLowerCase().includes(q),
    );
  }, [availableEffects, searchQuery]);

  const groupedEffects = useMemo(() => {
    const groups: Array<{
      category: AudioEffectCategory;
      label: string;
      items: AudioEffectDef[];
    }> = [];
    for (const cat of CATEGORY_ORDER) {
      const items = filteredEffects.filter((d) => d.category === cat);
      if (items.length > 0) {
        groups.push({ category: cat, label: CATEGORY_LABELS[cat], items });
      }
    }
    return groups;
  }, [filteredEffects]);
  const searching = searchQuery.trim().length > 0;
  const toggleCategory = (cat: string) =>
    setCollapsedCategories((prev) => {
      const next = new Set(prev);
      if (next.has(cat)) next.delete(cat);
      else next.add(cat);
      return next;
    });

  const favoriteKinds = audioState.favorites;
  const favoriteEffects = useMemo(
    () => availableEffects.filter((d) => favoriteKinds.includes(d.kind)),
    [availableEffects, favoriteKinds],
  );

  const filteredPresets = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const all = Object.entries(AUDIO_PRESETS).flatMap(([kind, presets]) =>
      presets.map((preset) => ({ kind, preset })),
    );
    if (!q) return all;
    return all.filter(
      ({ kind, preset }) =>
        preset.name.toLowerCase().includes(q) || kind.toLowerCase().includes(q),
    );
  }, [searchQuery]);

  const appliedEffects = useMemo(
    () => ((clip?.appliedEffects ?? clip?.details?.appliedEffects ?? []) as AppliedEffect[]),
    [clip],
  );

  const applyToClip = (kind: string, params?: Record<string, number | string | boolean>) => {
    if (clip && !audioClipSelected) {
      showEditorNotice("Selected clip has no audio component — pick an audio clip, or use Track scope");
      return;
    }
    if (!clipId) {
      showEditorNotice("Select an audio clip first");
      return;
    }
    const def = availableEffects.find((d) => d.kind === kind);
    const existing = appliedEffects.find((e) => e.kind === kind);
    const merged = {
      ...(def ? defaultAudioParams(def) : {}),
      ...(params ?? {}),
    };
    if (existing) {
      dispatch(updateEffectParams(clipId, existing.id, merged));
      showEditorNotice(`Updated ${def?.name ?? kind}`);
      return;
    }
    dispatch(applyEffect(clipId, kind, merged));
    showEditorNotice(`Applied ${def?.name ?? kind} to clip`);
  };

  const applyToTrack = (kind: string, params?: Record<string, number | string | boolean>) => {
    if (!trackId) {
      showEditorNotice("No audio track — add one to the timeline first");
      return;
    }
    const def = availableEffects.find((d) => d.kind === kind);
    const merged = {
      ...(def ? defaultAudioParams(def) : {}),
      ...(params ?? {}),
    };
    const state = engineStore.getState();
    const t = state.tracks[trackId];
    const chain = (t?.appliedEffects ?? []) as import("../../engine/engine-core").AppliedEffect[];
    const effect: import("../../engine/engine-core").AppliedEffect = {
      id: nanoid(),
      kind,
      params: merged,
      enabled: true,
    };
    engineStore.beginBatch();
    engineStore.dispatch(setTrackEffects(trackId, [...chain, effect]));
    engineStore.endBatch(`Apply ${def?.name ?? kind} to track`);
    showEditorNotice(`Applied ${def?.name ?? kind} to the track chain`);
  };

  const applyWithScope = (kind: string, params?: Record<string, number | string | boolean>) => {
    if (scope === "range") {
      if (clip && !audioClipSelected) {
        showEditorNotice("Selected clip has no audio component — ranges live on audio clips");
        return;
      }
      const ctx = getRangeContext();
      if (!ctx) {
        showEditorNotice("Select a time range first (drag on the clip)");
        return;
      }
      const def = availableEffects.find((d) => d.kind === kind);
      applyEffectToRange(
        kind,
        { ...(def ? defaultAudioParams(def) : {}), ...(params ?? {}) },
      );
      return;
    }
    if (scope === "track") {
      applyToTrack(kind, params);
      return;
    }
    applyToClip(kind, params);
  };

  const handleTool = (label: string, kind?: string) => {
    if (kind) {
      applyWithScope(kind);
      return;
    }
    if (label === "Silence Detect") {
      if (!clipId || !audioClipSelected) {
        showEditorNotice("Select an audio clip first");
        return;
      }
      setSilencePanelOpen(true);
    }
  };

  const scopeSelector = (
    <div className="flex items-center gap-1 px-2 py-1 border-b border-border/20 flex-none">
      <span className="text-[8px] uppercase tracking-wider text-muted-foreground/60 mr-0.5">Scope</span>
      {(["clip", "range", "track"] as Scope[]).map((s) => (
        <button
          key={s}
          type="button"
          onClick={() => setScope(s)}
          title={
            s === "clip"
              ? "Apply to the whole selected clip"
              : s === "range"
                ? "Apply only to the selected time range"
                : "Insert into the track chain (post-mix insert, Core Console)"
          }
          className={cn(
            "px-2 py-0.5 rounded text-[9px] font-semibold uppercase tracking-wide border transition-colors",
            scope === s
              ? "bg-[#A78BFA]/20 text-[#A78BFA] border-[#A78BFA]/40"
              : "text-muted-foreground hover:text-foreground border-transparent hover:bg-white/5",
          )}
        >
          {s}
        </button>
      ))}
      {scope === "range" && !getRangeContext() && (
        <span className="text-[8px] text-amber-400/80 ml-1">select a range first</span>
      )}
    </div>
  );

  return (
    <div className="flex flex-col h-full w-full bg-transparent select-none text-[11px] overflow-hidden">
      {/* Tab bar — one horizontal row, overflow only when necessary */}
      <div
        className="flex items-center border-b border-border/30 bg-[#0E1015] px-1 h-8 gap-0.5 flex-none flex-nowrap overflow-x-auto scrollbar-none"
        role="tablist"
        aria-label="Browser tabs"
      >
        {BROWSER_TABS.map(({ id, label, title }) => (
          <button
            key={id}
            role="tab"
            aria-selected={tab === id}
            title={title ?? label}
            onClick={() => setTab(id)}
            className={cn(
              "px-2 py-1 text-[9px] font-medium rounded transition-colors whitespace-nowrap flex-none",
              tab === id
                ? "bg-[#A78BFA]/20 text-[#A78BFA] border border-[#A78BFA]/30"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            {label}
          </button>
        ))}
      </div>

      {/* Search */}
      <div className="p-2 border-b border-border/20 flex-none">
        <div className="relative flex items-center">
          <Search className="w-3.5 h-3.5 absolute left-2 text-muted-foreground" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={tab === "media" ? "Search audio media..." : tab === "effects" || tab === "favorites" ? "Search effects..." : tab === "presets" ? "Search presets..." : "Search tools..."}
            className="w-full bg-[#171920] border border-white/5 rounded pl-7 pr-2 py-1 text-[10px] text-foreground placeholder:text-muted-foreground/60 focus:outline-none focus:border-[#A78BFA]/40"
          />
        </div>
      </div>

      {(tab === "effects" || tab === "tools" || tab === "favorites") && scopeSelector}

      <div className="flex-1 min-h-0 overflow-y-auto px-2 py-1 space-y-0.5 custom-scrollbar">
        {tab === "media" && <MediaTab searchQuery={searchQuery} />}
        {tab === "effects" && (
          <>
            {groupedEffects.length === 0 ? (
              <p className="p-3 text-center text-[9.5px] text-muted-foreground/70">No effects match the search.</p>
            ) : (
              groupedEffects.map(({ category, label, items }) => {
                const collapsed = !searching && collapsedCategories.has(category);
                return (
                  <div key={category} className="space-y-0.5 pt-0.5">
                    <button
                      type="button"
                      onClick={() => toggleCategory(category)}
                      aria-expanded={!collapsed}
                      className="w-full flex items-center gap-1 h-6 px-1 rounded text-[8px] font-bold uppercase tracking-[0.18em] text-muted-foreground/80 hover:text-foreground hover:bg-white/5"
                    >
                      {collapsed ? (
                        <ChevronRight className="w-3 h-3" />
                      ) : (
                        <ChevronDown className="w-3 h-3" />
                      )}
                      <span className="flex-1 text-left">{label}</span>
                      <span className="text-[7px] font-mono text-muted-foreground/50 tabular-nums">
                        {items.length}
                      </span>
                    </button>
                    {!collapsed &&
                      items.map((def) => (
                        <EffectRow key={def.kind} def={def} onAdd={() => applyWithScope(def.kind)} />
                      ))}
                  </div>
                );
              })
            )}
          </>
        )}

        {tab === "presets" && (
          <>
            {filteredPresets.length === 0 ? (
              <p className="p-3 text-center text-[9.5px] text-muted-foreground/70">No presets match the search.</p>
            ) : (
              filteredPresets.map(({ kind, preset }) => (
                <button
                  key={`${kind}-${preset.id}`}
                  onClick={() => {
                    applyToClip(kind, preset.params);
                  }}
                  className="w-full text-left p-1.5 rounded bg-[#171920]/60 border border-white/5 hover:border-[#A78BFA]/30 transition-colors"
                >
                  <div className="text-[9.5px] font-medium text-foreground">{preset.name}</div>
                  <div className="text-[8px] text-muted-foreground capitalize">{kind.replace(/-/g, " ")}</div>
                </button>
              ))
            )}
          </>
        )}

        {tab === "tools" && (
          <div className="grid grid-cols-2 gap-1.5 pt-1">
            {TOOLS.map((tool) => {
              const Icon = tool.icon;
              return (
                <button
                  key={tool.label}
                  onClick={() => handleTool(tool.label, tool.kind)}
                  className="px-2 py-1.5 rounded bg-[#171920] hover:bg-[#A78BFA]/20 hover:border-[#A78BFA]/40 border border-white/5 text-[9.5px] font-medium text-foreground flex items-center justify-between transition-colors"
                >
                  <span>{tool.label}</span>
                  <Icon className="w-3 h-3 text-[#A78BFA]" />
                </button>
              );
            })}
          </div>
        )}

        {tab === "favorites" && (
          <>
            {favoriteEffects.length === 0 ? (
              <FavoritesEmptyState />
            ) : (
              favoriteEffects.map((def) => (
                <EffectRow key={def.kind} def={def} onAdd={() => applyWithScope(def.kind)} />
              ))
            )}
          </>
        )}
      </div>

      {silencePanelOpen && clipId && (
        <AutoCutSilencePanel clipId={clipId} onClose={() => setSilencePanelOpen(false)} />
      )}
    </div>
  );
}
