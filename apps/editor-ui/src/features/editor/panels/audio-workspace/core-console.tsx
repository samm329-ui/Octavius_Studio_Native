/**
 * core-console.tsx — the Core Production Console (the reference's
 * "Channel Console"): toolbar + processing modules, one component,
 * always visible in row 2 of the workspace.
 *
 * Console bar: Channel Console · Insert Chain · Automation · Analysis ·
 * Meters — they switch this panel's content, never spawn overlapping
 * windows. Right side: the A-channel selector (pins the workspace track —
 * console, rack, strips and inspector follow) and the Presets selector
 * for the rack-selected effect (real registry presets, scope-aware).
 *
 * Default view (Channel Console): Equalizer · Dynamics · Limiter ·
 * Stereo — the reference's four modules, fluid proportions
 * (EQ 1.9f · Dynamics 1.65f · Limiter 1f · Stereo 1.05f with fixed minimums,
 * whole console scrolls horizontally below ~905px rather than crushing
 * rotary controls). Output metering lives in the bottom Analysis workspace.
 *
 * No phantom processors: every visible control reads/writes the track's
 * canonical slots — EQ (parametric-eq / graphic-eq), compressor, limiter,
 * stereo-tools, amplify-gain — or is display-only metering of the real tap.
 */

import React, { useMemo } from "react";
import { cn } from "@/lib/utils";
import { ChevronDown, Sliders, Diamond, Activity, Gauge, LayoutGrid } from "lucide-react";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { selectSelection } from "../../engine/selectors";
import { useAudioEditor, type AudioConsoleTab } from "./audio-editor-store";
import { useWorkspaceTrack, useOrderedAudioTracks } from "./use-workspace-track";
import { getClipRangeEffects } from "../../engine/range-effects";
import { getAudioEffectDef } from "../../data/audio-effects";
import { applyPreset, clearPreset, getAudioPresets } from "../../engine/apply-audio-preset";
import { attachmentPseudoEffect } from "./rack-target";
import { ConsoleEq } from "./console-eq";
import { ConsoleDynamics } from "./console-dynamics";
import { ConsoleLimiter } from "./console-limiter";
import { ConsoleStereo } from "./console-stereo";
import { ConsoleMeters } from "./console-meters";
import { EffectRack } from "./effect-rack";
import { AutomationDock } from "./automation-dock";
import { AnalysisDock } from "./analysis-dock";
import { WS_PANEL } from "./ws-theme";

const CONSOLE_TABS: Array<{ id: AudioConsoleTab; label: string; icon: React.ReactNode }> = [
  { id: "console", label: "Channel Console", icon: <LayoutGrid className="w-3 h-3" /> },
  { id: "insert", label: "Insert Chain", icon: <Sliders className="w-3 h-3" /> },
  { id: "automation", label: "Automation", icon: <Diamond className="w-3 h-3" /> },
  { id: "analysis", label: "Analysis", icon: <Activity className="w-3 h-3" /> },
  { id: "meters", label: "Meters", icon: <Gauge className="w-3 h-3" /> },
];

export function CoreConsole() {
  const dispatch = useEngineDispatch();
  const { state: audioState, store } = useAudioEditor();
  const state = useEngineSelector((s) => s);
  const selection = useEngineSelector(selectSelection);
  const { track, trackId, contextClip } = useWorkspaceTrack();
  const audioTracks = useOrderedAudioTracks();

  const tab = audioState.consoleTab;

  /** Rack-selected effect across all three scopes (for the Presets menu). */
  const selectedPresetTarget = useMemo(() => {
    const selId = audioState.selectedRackEffectId;
    if (!selId) return null;
    if (selId.startsWith("range:")) {
      const rangeId = selId.slice("range:".length);
      if (contextClip) {
        const att = getClipRangeEffects(contextClip).find((a) => a.id === rangeId);
        if (att) return { scope: "range" as const, clip: contextClip, attachment: att, effect: attachmentPseudoEffect(att) };
      }
      return null;
    }
    const trackEffect = (track?.appliedEffects ?? []).find((e) => e.id === selId);
    if (trackEffect && trackId) return { scope: "track" as const, trackId, effect: trackEffect };
    const clipEffect = contextClip && (contextClip.appliedEffects ?? contextClip.details?.appliedEffects as any[] | undefined ?? []).find((e: any) => e.id === selId);
    if (clipEffect && contextClip) return { scope: "clip" as const, clip: contextClip, effect: clipEffect };
    return null;
  }, [audioState.selectedRackEffectId, track, trackId, contextClip]);

  const selectedDef = selectedPresetTarget ? getAudioEffectDef(selectedPresetTarget.effect.kind) : null;
  const presets = getAudioPresets(selectedPresetTarget?.effect.kind ?? "");
  const appliedPresetId =
    typeof (selectedPresetTarget?.effect.params as Record<string, unknown> | undefined)?.__preset === "string"
      ? String((selectedPresetTarget!.effect.params as Record<string, unknown>).__preset)
      : "";
  const appliedPresetName = presets.find((p) => p.id === appliedPresetId)?.name ?? null;

  const stripIndex = trackId ? audioTracks.findIndex((t) => t.id === trackId) : -1;
  const stripLabel = stripIndex >= 0 ? `A${stripIndex + 1}` : "A?";

  const audioClips = useMemo(
    () =>
      trackId
        ? Object.values(state.clips).filter(
            (c) =>
              c.trackId === trackId &&
              (c.type === "audio" || (c.details as { hasAudio?: boolean } | undefined)?.hasAudio),
          )
        : [],
    [state.clips, trackId],
  );
  void selection;

  return (
    <div
      className={`h-full w-full ${WS_PANEL} flex flex-col min-h-0 overflow-hidden select-none`}
      role="region"
      aria-label="Channel console"
    >
      {/* ── Console bar ─────────────────────────────────────────────── */}
      <div className="h-10 flex-none flex items-stretch gap-1 px-2 border-b border-[#20222D] bg-[#151720]">
        <div className="flex items-stretch min-w-0 overflow-x-auto scrollbar-none" role="tablist" aria-label="Console tabs">
          {CONSOLE_TABS.map((t) => {
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                role="tab"
                aria-selected={active}
                onClick={() => store.setConsoleTab(t.id)}
                className={cn(
                  "relative h-full px-3 flex items-center gap-1.5 text-[11px] font-medium transition-colors whitespace-nowrap flex-none outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-[#A78BFA]/60",
                  active ? "text-[#E7E8EF]" : "text-[#858A99] hover:text-[#C9CBD4]",
                )}
              >
                {t.icon}
                <span className="hidden sm:inline">{t.label}</span>
                {active && (
                  <span aria-hidden className="absolute left-2 right-2 bottom-0 h-[2px] rounded-t-full bg-[#A78BFA]" />
                )}
              </button>
            );
          })}
        </div>
        <div className="flex-1" />
        <div className="flex items-center gap-1.5">
        {/* Channel selector — pins the workspace track */}
        <div className="relative flex-none">
          <select
            aria-label="Selected channel"
            value={trackId ?? ""}
            onChange={(e) => store.setSelectedTrackId(e.target.value || null)}
            className="appearance-none h-7 max-w-[132px] sm:max-w-[168px] bg-[#1B1E28] border border-[#292C37] rounded-md pl-2.5 pr-6 text-[10px] font-medium text-[#E7E8EF] focus:outline-none focus:border-[#A78BFA]/50 cursor-pointer"
            title="Channel the console operates on"
          >
            {!trackId && <option value="">No audio track</option>}
            {audioTracks.map((t, i) => (
              <option key={t.id} value={t.id}>
                A{i + 1} – {t.name || "Audio"}
              </option>
            ))}
          </select>
          <ChevronDown className="pointer-events-none absolute right-1.5 top-1/2 -translate-y-1/2 w-3 h-3 text-[#858A99]" />
        </div>
        {/* Presets — for the rack-selected effect, real registry presets */}
        <div className="relative flex-none">
          <select
            aria-label="Presets for the selected effect"
            disabled={!selectedPresetTarget || presets.length === 0}
            value={appliedPresetId}
            onChange={(e) => {
              const v = e.target.value;
              if (!selectedPresetTarget) return;
              if (v === "") {
                void clearPreset(dispatch, selectedPresetTarget);
                return;
              }
              void applyPreset(dispatch, selectedPresetTarget, v);
            }}
            className="appearance-none h-7 max-w-[120px] sm:max-w-[150px] bg-[#1B1E28] border border-[#292C37] rounded-md pl-2.5 pr-6 text-[10px] font-medium text-[#E7E8EF] focus:outline-none focus:border-[#A78BFA]/50 disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            title={
              !selectedPresetTarget
                ? "Select an effect in the insert chain to apply its presets"
                : presets.length === 0
                  ? "This effect has no registered presets"
                  : `Applied: ${appliedPresetName ?? "none"} — applies to ${selectedDef?.name ?? "effect"}`
            }
          >
            <option value="">{appliedPresetName ? `Preset: ${appliedPresetName}` : "Presets…"}</option>
            {presets.map((p) => (
              <option key={p.id} value={p.id}>{p.name}</option>
            ))}
          </select>
          <ChevronDown className="pointer-events-none absolute right-1.5 top-1/2 -translate-y-1/2 w-3 h-3 text-[#858A99]" />
        </div>
        </div>
      </div>

      {/* ── Body ─────────────────────────────────────────────────────── */}
      {tab === "console" && (
        <div className="flex-1 min-h-0 overflow-x-auto overflow-y-hidden custom-scrollbar">
          <div
            className="grid h-full min-w-[848px]"
            style={{
              gridTemplateColumns:
                "minmax(232px, 1.9fr) minmax(300px, 1.65fr) minmax(160px, 1fr) minmax(156px, 1.05fr)",
            }}
          >
            <ConsoleEq trackId={trackId} />
            <ConsoleDynamics trackId={trackId} />
            <ConsoleLimiter trackId={trackId} />
            <ConsoleStereo trackId={trackId} />
          </div>
        </div>
      )}
      {tab === "insert" && (
        <div className="flex-1 min-h-0">
          <EffectRack fill />
        </div>
      )}
      {tab === "automation" && (
        <div className="flex-1 min-h-0">
          <AutomationDock />
        </div>
      )}
      {tab === "analysis" && (
        <div className="flex-1 min-h-0">
          <AnalysisDock />
        </div>
      )}
      {tab === "meters" && (
        <div className="flex-1 min-h-0">
          <ConsoleMeters />
        </div>
      )}
    </div>
  );
}
