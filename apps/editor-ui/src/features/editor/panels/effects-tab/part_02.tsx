// Part 2 of the split module (mechanical; logic unchanged).
import type { SubTab } from "./part_01";
import { EffectCard } from "./part_01";
import React, { useState, useMemo, useCallback } from "react";
import { cn } from "@/lib/utils";
import { Input } from "@/components/ui/input";
import {
  Search,
  ChevronDown,
  ChevronRight,
  Star,
  Timer,
} from "lucide-react";
import {
  TAB_GLYPHS,
} from "@/components/shared/octavius-icons";
import {
  ADOPTED_TRANSITIONS,
} from "../../data/adopted-transitions";
import { AdoptedTransitionBrowser } from "../adopted-transition-panel";
import {
  VIDEO_EFFECTS,
  VideoEffectDef,
  EFFECT_CATEGORY_LABELS,
  EFFECT_CATEGORY_ORDER,
  getEffectsByCategory,
  isEffectDisabled,
} from "../../data/video-effects";
import {
  AUDIO_EFFECTS,
  AudioEffectDef,
  AUDIO_CATEGORY_ORDER,
  AUDIO_CATEGORY_LABELS,
  AUDIO_EFFECT_REMOVED_KINDS,
  getAudioEffectDef,
  defaultAudioParams,
} from "../../data/audio-effects";
import { setDragData } from "@/components/shared/drag-data";
import { useEngineSelection, useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectClipAtPlayhead } from "../../engine/selectors";
import { pickApplyTargetClip } from "../../utils/effect-apply-target";
import { engineStore, newEffectId } from "../../engine/engine-core";
import { usePresetStore, DEFAULT_PRESETS } from "../../store/use-preset-store";


export const CategorySection: React.FC<{
  label: string;
  icon?: React.ReactNode;
  count: number;
  defaultOpen?: boolean;
  children: React.ReactNode;
}> = ({ label, count, defaultOpen = false, children }) => {
  const [open, setOpen] = useState(defaultOpen);

  if (count === 0) return null;

  return (
    <div className="border-b border-border/10 last:border-b-0">
      <button
        onClick={() => setOpen(!open)}
        className="flex items-center gap-1.5 w-full px-2.5 py-[7px] hover:bg-white/[0.03] transition-colors text-left group min-w-0 overflow-hidden"
      >
        <span className="shrink-0 text-muted-foreground/50 group-hover:text-foreground/70 transition-colors">
          {open ? <ChevronDown className="w-2.5 h-2.5" /> : <ChevronRight className="w-2.5 h-2.5" />}
        </span>
        <span className="min-w-0 flex-1 truncate text-[10px] font-light tracking-[0.14em] text-muted-foreground/70 group-hover:text-foreground/80 transition-colors uppercase text-left">
          {label}
        </span>
        <span className="shrink-0 ml-auto text-[9px] font-light tracking-wide text-muted-foreground/35 tabular-nums">{count}</span>
      </button>

      {open && <div className="pb-1 pt-0.5">{children}</div>}
    </div>
  );
};

export const EffectsSubTab: React.FC<{ search: string }> = ({ search }) => {
  const engineSelection = useEngineSelection();
  const activeClip = useEngineSelector(selectActiveClip);
  const legacyActiveIds = activeClip ? [activeClip.id] : [];
  const activeIds = engineSelection.length > 0 ? engineSelection : legacyActiveIds;
  const allClips = useEngineSelector((p: any) => p.clips || {});
  const engineDispatch = useEngineDispatch();

  const handleApplyEffect = useCallback(
    (effect: VideoEffectDef) => {
      if (isEffectDisabled(effect.kind)) return;
      const clipId = pickApplyTargetClip({
        selectionIds: activeIds,
        allClips,
        interactionClip: activeClip,
        preferredType: "video",
      });
      if (!clipId) return;

      const params: Record<string, number | string | boolean> = {};
      effect.controls.forEach((ctrl) => {
        params[ctrl.key] = ctrl.default;
      });

      // Use engine APPLY_EFFECT command — reads/writes engine state only
      engineDispatch({
        type: "APPLY_EFFECT",
        payload: {
          clipId,
          effect: {
            id: newEffectId(effect.kind),
            kind: effect.kind,
            params,
            enabled: true,
          },
        },
      });
      // Select the real target so the Effect Control Panel shows it immediately.
      engineDispatch({ type: "SET_SELECTION", payload: { clipIds: [clipId] } });
    },
    [activeIds, allClips, activeClip, engineDispatch]
  );

  const filteredByCategory = useMemo(() => {
    const q = search.toLowerCase();
    return EFFECT_CATEGORY_ORDER.map((cat) => {
      const effects = getEffectsByCategory(cat).filter(
        (e) =>
          !q ||
          e.name.toLowerCase().includes(q) ||
          e.description.toLowerCase().includes(q)
      );
      return { cat, effects };
    }).filter(({ effects }) => effects.length > 0);
  }, [search]);

  // Preset hooks
  const { getFavoritePresets, getRecentPresets, allPresets } = usePresetStore();

  // Get unique effect kinds that have presets
  const presetEffectKinds = useMemo(() => {
    const kinds = new Set<string>();
    allPresets.forEach(p => kinds.add(p.effectKind));
    return Array.from(kinds);
  }, [allPresets]);

  const favoritePresets = getFavoritePresets;
  const recentPresets = getRecentPresets;

  const handleApplyPreset = useCallback((preset: typeof DEFAULT_PRESETS[0]) => {
    const clipId = pickApplyTargetClip({
      selectionIds: activeIds,
      allClips,
      interactionClip: activeClip,
      preferredType: "video",
    });
    if (!clipId) return;

    const effectDef = VIDEO_EFFECTS.find((e) => e.kind === preset.effectKind);
    if (!effectDef) return;

    engineDispatch({
      type: "APPLY_EFFECT",
      payload: {
        clipId,
        effect: {
          id: newEffectId(preset.effectKind),
          kind: preset.effectKind,
          params: { ...preset.params },
          enabled: true,
        },
      },
    });
    engineDispatch({ type: "SET_SELECTION", payload: { clipIds: [clipId] } });
  }, [activeIds, allClips, activeClip, engineDispatch]);

  return (
    <div>
      {filteredByCategory.length === 0 ? (
        <div className="flex items-center justify-center h-24 text-xs text-muted-foreground px-4 text-center">
          No effects match "{search}"
        </div>
      ) : (
        <>
      {!activeIds[0] && (
        <div className="mx-2.5 mb-2 mt-1 px-2.5 py-2 rounded bg-gray-500/10 border border-gray-500/20 text-[10px] text-gray-400/80 leading-relaxed">
          Select a clip in the timeline to apply effects
        </div>
      )}

      {/* Quick Presets Section */}
      {activeIds[0] && (favoritePresets.length > 0 || recentPresets.length > 0) && (
        <div className="border-b border-border/20">
          <div className="px-2.5 py-1.5">
            <span className="text-[10px] font-medium text-muted-foreground uppercase tracking-wide">
              Quick Presets
            </span>
          </div>
          
          {/* Favorites Row */}
          {favoritePresets.length > 0 && (
            <div className="flex gap-1 px-2.5 pb-2 overflow-x-auto">
              {favoritePresets.slice(0, 5).map(preset => (
                <button
                  key={preset.id}
                  onClick={() => handleApplyPreset(preset)}
                  className="flex-shrink-0 px-2 py-1 rounded bg-gray-500/10 text-[10px] text-gray-400 hover:bg-gray-500/20 transition-colors"
                >
                  <Star className="mr-0.5 inline-block h-2.5 w-2.5 align-[-1px]" fill="currentColor" strokeWidth={1.5} aria-hidden />{preset.name}
                </button>
              ))}
            </div>
          )}
          
          {/* Recent Row */}
          {recentPresets.length > 0 && (
            <div className="flex gap-1 px-2.5 pb-2 overflow-x-auto">
              {recentPresets.slice(0, 5).map(preset => (
                <button
                  key={preset.id}
                  onClick={() => handleApplyPreset(preset)}
                  className="flex-shrink-0 px-2 py-1 rounded bg-muted/30 text-[10px] text-muted-foreground hover:bg-muted/50 transition-colors"
                >
                  <Timer className="mr-0.5 inline-block h-2.5 w-2.5 align-[-1px]" strokeWidth={1.5} aria-hidden />{preset.name}
                </button>
              ))}
            </div>
          )}
        </div>
      )}

      {filteredByCategory.map(({ cat, effects }) => (
        <CategorySection
          key={cat}
          label={EFFECT_CATEGORY_LABELS[cat]}
          count={effects.length}
          defaultOpen={search.length > 0 || ["adjust", "color-correction", "blur-sharpen"].includes(cat)}
        >
          {effects.map((effect) => (
            <EffectCard key={effect.id} effect={effect} onApply={handleApplyEffect} disabled={isEffectDisabled(effect.kind)} />
          ))}
        </CategorySection>
      ))}
      </>
      )}
    </div>
  );
};

export const AudioEffectCard: React.FC<{
  def: AudioEffectDef;
  onApply: (def: AudioEffectDef) => void;
}> = ({ def, onApply }) => {
  const status = def.status;
  const disabled = status === "stub" || status === "analysis";

  const handleDragStart = useCallback(
    (e: React.DragEvent) => {
      if (disabled) { e.preventDefault(); return; }
      e.dataTransfer.effectAllowed = "copy";
      const payload = { type: "audio-effect", kind: def.kind, name: def.name };
      setDragData(payload);
      e.dataTransfer.setData("text/plain", JSON.stringify(payload));
    },
    [def, disabled]
  );

  return (
    <div
      data-no-panel-toggle
      draggable={!disabled}
      onDragStart={handleDragStart}
      onDoubleClick={disabled ? undefined : (e: React.MouseEvent) => { e.stopPropagation(); onApply(def); }}
      title={
        disabled
          ? `${def.name} — ${status === "analysis" ? "analysis only" : "coming soon"}`
          : `${def.name} — ${def.description}\n\nDouble-click to apply | Drag to clip`
      }
      className={cn(
        "group flex items-center gap-2 px-2.5 py-1.5 rounded transition-colors select-none",
        disabled
          ? "opacity-40 cursor-not-allowed"
          : "cursor-grab active:cursor-grabbing hover:bg-white/8"
      )}
    >
      <div className={cn("flex-none w-1 h-5 flex flex-col gap-[2px] justify-center", disabled ? "opacity-20" : "opacity-30 group-hover:opacity-60")}>
        {[0, 1, 2].map((i) => (
          <div key={i} className="w-1 h-[2px] rounded-full bg-current" />
        ))}
      </div>

      <span className="text-[11px] font-light tracking-wide text-foreground/75 truncate flex-1 leading-tight">{def.name}</span>

      {status === "analysis" ? (
        <span className="text-[9px] font-light tracking-wide text-muted-foreground/50 shrink-0 italic">Analysis</span>
      ) : status === "stub" ? (
        <span className="text-[9px] font-light tracking-wide text-muted-foreground/50 shrink-0 italic">Soon</span>
      ) : status === "preview" ? (
        <span className="text-[9px] font-light tracking-wide text-amber-400/70 shrink-0">Preview</span>
      ) : null}

      {disabled ? null : (
        <button
          onClick={(e) => { e.stopPropagation(); onApply(def); }}
          className="opacity-0 group-hover:opacity-100 transition-opacity text-[9px] font-light tracking-wide text-primary/70 hover:text-primary px-1.5 py-0.5 rounded bg-primary/10 hover:bg-primary/15 shrink-0"
        >
          Apply
        </button>
      )}
    </div>
  );
};

export const AudioSubTab: React.FC<{ search: string }> = ({ search }) => {
  const engineSelection = useEngineSelection();
  const activeClip = useEngineSelector(selectActiveClip);
  const playheadClip = useEngineSelector(selectClipAtPlayhead);
  const legacyActiveIds = activeClip ? [activeClip.id] : [];
  const activeIds = engineSelection.length > 0 ? engineSelection : legacyActiveIds;
  const allClips = useEngineSelector((p: any) => p.clips || {});
  const engineDispatch = useEngineDispatch();

  // Route audio effects to audio clips: preferred-type in selection, then the
  // clip under the playhead, then the selected clip. This fixes the bug where a
  // linked [video, audio] selection sent audio effects to the video clip.
  const applyClipId = pickApplyTargetClip({
    selectionIds: activeIds,
    allClips,
    interactionClip: playheadClip ?? activeClip,
    preferredType: "audio",
  });

  const handleApplyEffect = useCallback(
    (def: AudioEffectDef) => {
      if (def.status === "stub" || def.status === "analysis") return;
      const clipId = applyClipId;
      if (!clipId) return;
      const effectId = newEffectId(def.kind);
      const targetClip = allClips[clipId];
      console.log("[AUDIO EFFECT APPLY]", {
        selection: activeIds,
        targetClipId: targetClip?.id,
        targetType: targetClip?.type,
        effectId,
      });
      engineDispatch({
        type: "APPLY_EFFECT",
        payload: {
          clipId,
          effect: {
            id: effectId,
            kind: def.kind,
            params: defaultAudioParams(def),
            enabled: true,
          },
        },
      });
      // Select the real target so the Effect Control Panel shows it immediately.
      engineDispatch({ type: "SET_SELECTION", payload: { clipIds: [clipId] } });
    },
    [applyClipId, allClips, activeIds, engineDispatch]
  );

  const filteredByCategory = useMemo(() => {
    const q = search.toLowerCase();
    return AUDIO_CATEGORY_ORDER.map((cat) => {
      const effects = AUDIO_EFFECTS.filter(
        (e) =>
          e.category === cat &&
          !AUDIO_EFFECT_REMOVED_KINDS.has(e.kind) &&
          (!q || e.name.toLowerCase().includes(q) || e.description.toLowerCase().includes(q))
      );
      return { cat, effects };
    }).filter(({ effects }) => effects.length > 0);
  }, [search]);

  return (
    <div>
      {filteredByCategory.length === 0 ? (
        <div className="flex items-center justify-center h-24 text-xs text-muted-foreground px-4 text-center">
          No audio effects match "{search}"
        </div>
      ) : (
        filteredByCategory.map(({ cat, effects }) => (
          <CategorySection
            key={cat}
            label={AUDIO_CATEGORY_LABELS[cat]}
            count={effects.length}
            defaultOpen={search.length > 0 || ["volume", "eq", "dynamics"].includes(cat)}
          >
            {effects.map((def) => (
              <AudioEffectCard key={def.kind} def={def} onApply={handleApplyEffect} />
            ))}
          </CategorySection>
        ))
      )}
    </div>
  );
};

export const EffectsTab: React.FC = () => {
  const [subTab, setSubTab] = useState<SubTab>("effects");
  const [search, setSearch] = useState("");

  const effectCount = VIDEO_EFFECTS.length;
  const transitionCount = ADOPTED_TRANSITIONS.length;
  // Library pruning: the badge counts what the menu actually offers.
  const audioCount = AUDIO_EFFECTS.filter(
    (e) =>
      (e.status === "production" || e.status === "preview") &&
      !AUDIO_EFFECT_REMOVED_KINDS.has(e.kind)
  ).length;

  const tabBtn = (key: SubTab, icon: React.ReactNode, label: string, count: number) => (
    <button
      onClick={() => { setSubTab(key); setSearch(""); }}
      className={cn(
        "flex-1 min-w-0 flex items-center justify-center gap-1 py-1.5 text-[10px] font-light tracking-[0.12em] uppercase transition-colors border-b overflow-hidden",
        subTab === key
          ? "text-foreground border-primary/60"
          : "text-muted-foreground/60 border-transparent hover:text-foreground/60"
      )}
    >
      <span className="shrink-0 flex items-center">{icon}</span>
      <span className="min-w-0 truncate">{label}</span>
      <span className="shrink-0 text-[9px] font-light opacity-40 tabular-nums normal-case tracking-wide">{count}</span>
    </button>
  );

  return (
    <div className="flex flex-col h-full overflow-hidden">
      <div className="flex border-b border-border/40 shrink-0">
        {tabBtn("effects", <TAB_GLYPHS.effects size={18} />, "Effects", effectCount)}
        {tabBtn("audio", <TAB_GLYPHS.audio size={18} />, "Audio", audioCount)}
        {tabBtn("transitions", <TAB_GLYPHS.transitions size={18} />, "Transitions", transitionCount)}
      </div>

      {subTab !== "transitions" && (
        <div className="px-2 py-1.5 border-b border-border/30 shrink-0 min-w-0">
          <div className="relative min-w-0">
            <Search className="absolute left-2 top-1/2 -translate-y-1/2 w-3 h-3 text-muted-foreground pointer-events-none shrink-0" />
            <Input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={
                subTab === "effects" ? "Search effects…" : "Search audio effects…"
              }
              className="h-6 pl-6 text-xs bg-transparent border-border/40 min-w-0"
            />
          </div>
        </div>
      )}

      <div className="flex-1 overflow-y-auto no-scrollbar">
        {subTab === "effects" ? (
          <EffectsSubTab search={search} />
        ) : subTab === "audio" ? (
          <AudioSubTab search={search} />
        ) : (
          <AdoptedTransitionBrowser />
        )}
      </div>

      <div className="shrink-0 px-3 py-1.5 border-t border-border/30 text-[10px] text-muted-foreground/50 text-center">
        Double-click to apply · Drag to clip
      </div>
    </div>
  );
};

export default EffectsTab;