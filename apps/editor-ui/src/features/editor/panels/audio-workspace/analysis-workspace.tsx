"use client";

/**
 * analysis-workspace.tsx — bottom-right lower-workspace panel.
 *
 * Toolbar: Visualization (all five modules) | Waveform | Spectrogram |
 * Spectrum | 3D Analyzer | Loudness. The default is Visualization — five
 * fixed-grid modules side by side, each with its own boundary, minimum
 * width and aspect-safe canvas that fills without distortion. Focusing a
 * module swaps the grid for that module full-area; every module keeps its
 * own state, so switching back loses nothing.
 *
 * Module titles carry the reference's ◉ glyph; every figure inside is real
 * (decoded PCM → STFT / offline BS.1770 / native post-master tap). The 3D
 * Analyzer renders the offline STFT surface — labeled as such; the session
 * tap cannot feed a surface like this.
 */

import React from "react";
import { cn } from "@/lib/utils";
import {
  Activity,
  AudioWaveform,
  LayoutGrid,
  Rainbow,
  BarChart3,
  Box,
  Gauge,
} from "lucide-react";
import { useAudioEditor, type AudioAnalysisTab } from "./audio-editor-store";
import { useWorkspaceTrack } from "./use-workspace-track";
import { WaveformModule } from "./analysis-waveform";
import { SpectrogramModule } from "./analysis-spectrogram";
import { SpectrumModule } from "./analysis-spectrum";
import { Analyzer3DModule } from "./analysis-3d-analyzer";
import { OutputModule } from "./analysis-output";
import { AnalysisDock } from "./analysis-dock";

const TABS: Array<{ id: AudioAnalysisTab; label: string; icon: React.ReactNode; title?: string }> = [
  { id: "viz", label: "Visualization", icon: <LayoutGrid className="w-3 h-3" />, title: "All five modules side by side" },
  { id: "waveform", label: "Waveform", icon: <AudioWaveform className="w-3 h-3" /> },
  { id: "spectrogram", label: "Spectrogram", icon: <Rainbow className="w-3 h-3" /> },
  { id: "spectrum", label: "Spectrum", icon: <BarChart3 className="w-3 h-3" /> },
  { id: "analyzer3d", label: "3D Analyzer", icon: <Box className="w-3 h-3" />, title: "Offline STFT surface of the decoded clip" },
  { id: "loudness", label: "Loudness", icon: <Gauge className="w-3 h-3" />, title: "Whole-file BS.1770 measurement" },
];

function PanelChrome({
  title,
  children,
  className,
}: {
  title: string;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "min-w-0 min-h-0 flex flex-col rounded-[8px] border border-[#34354A] bg-[#11121E] overflow-hidden",
        className,
      )}
    >
      <div className="h-7 flex-none flex items-center gap-1.5 px-2 border-b border-[#28293A]">
        <span className="text-[#C06CFF] text-[11px] leading-none">◉</span>
        <span className="text-[8.5px] font-bold text-foreground/85 truncate">{title}</span>
      </div>
      <div className="flex-1 min-h-0">{children}</div>
    </div>
  );
}

export function AnalysisWorkspace() {
  const { state, store } = useAudioEditor();
  const { contextClip } = useWorkspaceTrack();
  const clip = contextClip; // audio-scoped selection (video-only ⇒ null ⇒ empty states)

  const tab = state.analysisTab;

  return (
    <section
      className="h-full min-h-0 flex flex-col bg-[#10111C] border border-[#292A3B] rounded-[10px] overflow-hidden select-none"
      role="region"
      aria-label="Analysis"
    >
      {/* Analysis toolbar */}
      <div className="h-9 flex-none flex items-center gap-1 px-1.5 border-b border-[#292A3B] bg-[#141522]">
        <Activity className="w-3.5 h-3.5 text-[#A78BFA] mx-1 flex-none" aria-hidden />
        <div className="flex items-center gap-0.5 min-w-0 overflow-x-auto scrollbar-none" role="tablist" aria-label="Analysis modules">
          {TABS.map((t) => (
            <button
              key={t.id}
              role="tab"
              aria-selected={tab === t.id}
              title={t.title ?? t.label}
              onClick={() => store.setAnalysisTab(t.id)}
              className={cn(
                "h-6 px-2 rounded flex items-center gap-1.5 text-[8.5px] font-semibold transition-colors whitespace-nowrap flex-none",
                tab === t.id
                  ? "bg-[#351456] border border-[#9C4CE4] text-[#F4EAFF]"
                  : "text-muted-foreground/70 hover:text-foreground border border-transparent",
              )}
            >
              {t.icon}
              <span className="hidden md:inline">{t.label}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Body */}
      {tab === "viz" && (
        <div className="flex-1 min-h-0 overflow-x-auto overflow-y-hidden custom-scrollbar">
          <div
            className="h-full min-h-0 grid gap-1.5 p-1.5"
            style={{
              gridTemplateColumns:
                "minmax(140px, 1fr) minmax(140px, 1fr) minmax(140px, 1fr) minmax(150px, 1fr) minmax(190px, 1.12fr)",
              minWidth: 780,
            }}
          >
            <PanelChrome title="Waveform"><WaveformModule clipId={clip?.id ?? null} /></PanelChrome>
            <PanelChrome title="Spectrogram"><SpectrogramModule clipId={clip?.id ?? null} /></PanelChrome>
            <PanelChrome title="Spectrum"><SpectrumModule clip={clip} /></PanelChrome>
            <PanelChrome title="3D Analyzer"><Analyzer3DModule clipId={clip?.id ?? null} /></PanelChrome>
            <PanelChrome title="Output"><OutputModule clip={clip} /></PanelChrome>
          </div>
        </div>
      )}
      {tab === "waveform" && (
        <div className="flex-1 min-h-0"><WaveformModule clipId={clip?.id ?? null} /></div>
      )}
      {tab === "spectrogram" && (
        <div className="flex-1 min-h-0"><SpectrogramModule clipId={clip?.id ?? null} /></div>
      )}
      {tab === "spectrum" && (
        <div className="flex-1 min-h-0"><SpectrumModule clip={clip} /></div>
      )}
      {tab === "analyzer3d" && (
        <div className="flex-1 min-h-0"><Analyzer3DModule clipId={clip?.id ?? null} /></div>
      )}
      {tab === "loudness" && (
        <div className="flex-1 min-h-0"><AnalysisDock defaultTab="loudness" /></div>
      )}
    </section>
  );
}
