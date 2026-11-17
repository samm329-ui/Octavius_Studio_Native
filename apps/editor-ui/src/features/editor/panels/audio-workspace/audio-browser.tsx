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
    <div className="flex items-center gap-1 px-2 py-1.5 border-b border-[#20222D] flex-none">
      <span className="text-[9px] font-medium text-[#5C606E] mr-0.5">Apply to</span>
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
          aria-pressed={scope === s}
          className={cn(
            "px-2.5 py-1 rounded-md text-[10px] font-medium border transition-colors",
            scope === s
              ? "bg-[rgba(167,139,250,0.16)] text-[#C4B5FD] border-[rgba(167,139,250,0.35)]"
              : "text-[#858A99] hover:text-[#E7E8EF] border-transparent hover:bg-white/[0.04]",
          )}
        >
          {s === "clip" ? "Clip" : s === "range" ? "Range" : "Track"}
        </button>
      ))}
      {scope === "range" && !getRangeContext() && (
        <span className="text-[9px] text-[#E9B45B] ml-1">Select a range first</span>
      )}
    </div>
  );

  return (
    <div className="flex flex-col h-full w-full bg-transparent select-none text-[11px] overflow-hidden">
      {/* Panel title */}
      <div className="h-9 flex-none flex items-center justify-between px-3 border-b border-[#20222D]">
        <span className="text-[11px] font-medium text-[#E7E8EF]">Library</span>
        <span className="text-[9px] font-mono text-[#5C606E]" style={{ fontVariantNumeric: "tabular-nums" }}>
          {tab === "media" ? "Project media"
            : tab === "presets" ? `${filteredPresets.length} presets`
            : tab === "effects" ? `${filteredEffects.length} effects`
            : tab === "favorites" ? `${favoriteEffects.length} pinned`
            : `${TOOLS.length} utilities`}
        </span>
      </div>

      {/* Tab bar — compact bottom-border style */}
      <div
        className="flex items-stretch border-b border-[#20222D] px-1 h-9 gap-0.5 flex-none flex-nowrap overflow-x-auto scrollbar-none"
        role="tablist"
        aria-label="Browser tabs"
      >
        {BROWSER_TABS.map(({ id, label, title }) => {
          const active = tab === id;
          return (
            <button
              key={id}
              role="tab"
              aria-selected={active}
              title={title ?? label}
              onClick={() => setTab(id)}
              className={cn(
                "relative h-full px-2.5 flex items-center text-[10px] font-medium whitespace-nowrap flex-none transition-colors outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-[#A78BFA]/60",
                active ? "text-[#E7E8EF]" : "text-[#858A99] hover:text-[#C9CBD4]",
              )}
            >
              {label === "Audio Tools" ? "Tools" : label}
              {active && (
                <span aria-hidden className="absolute left-2 right-2 bottom-0 h-[2px] rounded-t-full bg-[#A78BFA]" />
              )}
            </button>
          );
        })}
      </div>

      {/* Search */}
      <div className="p-2 border-b border-[#20222D] flex-none">
        <div className="relative flex items-center">
          <Search className="w-3.5 h-3.5 absolute left-2.5 text-[#5C606E]" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={tab === "media" ? "Search audio media…" : tab === "effects" || tab === "favorites" ? "Search effects…" : tab === "presets" ? "Search presets…" : "Search tools…"}
            aria-label="Search library"
            className="w-full bg-[#1B1E28] border border-[#292C37] rounded-md pl-8 pr-2 py-1.5 text-[11px] text-[#E7E8EF] placeholder:text-[#5C606E] focus:outline-none focus:border-[#A78BFA]/50"
          />
        </div>
      </div>

      {(tab === "effects" || tab === "tools" || tab === "favorites") && scopeSelector}

      <div className="flex-1 min-h-0 overflow-y-auto px-2 py-1 space-y-0.5 custom-scrollbar">
        {tab === "media" && <MediaTab searchQuery={searchQuery} />}
        {tab === "effects" && (
          <>
            {groupedEffects.length === 0 ? (
              <p className="p-3 text-center text-[10px] text-[#858A99]">No effects match the search.</p>
            ) : (
              groupedEffects.map(({ category, label, items }) => {
                const collapsed = !searching && collapsedCategories.has(category);
                return (
                  <div key={category} className="space-y-0.5 pt-0.5">
                    <button
                      type="button"
                      onClick={() => toggleCategory(category)}
                      aria-expanded={!collapsed}
                      className="w-full flex items-center gap-1 h-6 px-1 rounded text-[9px] font-medium text-[#A9ACB9] hover:text-[#E7E8EF] hover:bg-white/[0.04]"
                    >
                      {collapsed ? (
                        <ChevronRight className="w-3 h-3" />
                      ) : (
                        <ChevronDown className="w-3 h-3" />
                      )}
                      <span className="flex-1 text-left">{label}</span>
                      <span className="text-[8px] font-mono text-[#5C606E]">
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
              <p className="p-3 text-center text-[10px] text-[#858A99]">No presets match the search.</p>
            ) : (
              filteredPresets.map(({ kind, preset }) => (
                <button
                  key={`${kind}-${preset.id}`}
                  onClick={() => {
                    applyToClip(kind, preset.params);
                  }}
                  className="w-full text-left p-2 rounded-md bg-[#1B1E28] border border-[#292C37] hover:border-[#383C4A] transition-colors"
                >
                  <div className="text-[10px] font-medium text-[#E7E8EF]">{preset.name}</div>
                  <div className="text-[9px] text-[#858A99] capitalize">{kind.replace(/-/g, " ")}</div>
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
                  className="px-2 py-1.5 rounded-md bg-[#1B1E28] hover:bg-white/[0.06] border border-[#292C37] hover:border-[#383C4A] text-[10px] font-medium text-[#E7E8EF] flex items-center justify-between transition-colors"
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
