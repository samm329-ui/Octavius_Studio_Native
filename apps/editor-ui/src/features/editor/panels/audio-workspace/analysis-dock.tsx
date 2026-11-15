"use client";

/**
 * analysis-dock.tsx — Analysis tab of the processing dock.
 *
 * Instruments are grouped and every instrument is labeled LIVE (post-rack
 * session tap, updates during playback) or OFFLINE (full-file measurement at
 * the playhead). Nothing renders a fabricated figure: idle states say so.
 *
 * Groups:
 *   Monitoring — Peak/RMS bars, stereo correlation/width/balance (live tap), phase/vector scopes
 *   Spectral   — Spectrum (live bars / offline FFT at playhead)
 *   Loudness   — BS.1770 integrated/short-term/momentary, true peak, LRA + target delta
 *   Waveform   — live post-rack trace
 */

import React, { useState } from "react";
import { cn } from "@/lib/utils";
import {
  ResizableHandle,
  ResizablePanel,
  ResizablePanelGroup,
} from "@/components/ui/resizable";
import { useEngineSelector, useEnginePlayhead } from "../../engine";
import { resolveClipNativePath } from "../../engine/silence-native";
import { useWorkspaceTrack } from "./use-workspace-track";
import { VectorscopeGraph, PhaseScopeGraph } from "../components/audio-graphs";
import { Radio, FileAudio2, Gauge, AudioWaveform } from "lucide-react";
import { useLiveMeters, useOfflineAnalysis } from "./analysis-measure";
import { SpectrumBars, LiveTrace, Badge } from "./analysis-canvas";

type AnalysisTab = "monitoring" | "spectral" | "loudness" | "waveform";

const fmt = (v: number | null | undefined, digits = 1, suffix = ""): string =>
  v == null || !Number.isFinite(v) ? "—" : `${v.toFixed(digits)}${suffix}`;

const dbToHeight = (db: number | null | undefined) => {
  if (db == null || !Number.isFinite(db)) return 0;
  const clamped = Math.max(-60, Math.min(0, db));
  return ((clamped + 60) / 60) * 100;
};

const LOUDNESS_TARGETS = [
  { label: "-14 LUFS · streaming", value: -14 },
  { label: "-16 LUFS · podcast", value: -16 },
  { label: "-23 LUFS · broadcast", value: -23 },
  { label: "-9 LUFS · social", value: -9 },
] as const;

function useSelectedAudioClip() {
  const { contextClip } = useWorkspaceTrack();
  return contextClip;
}

export function AnalysisDock({ defaultTab = "monitoring" }: { defaultTab?: AnalysisTab } = {}) {
  const clip = useSelectedAudioClip();
  const clipId: string | null = clip?.id ?? null;
  const nativePath: string | null = clip ? resolveClipNativePath(clip) : null;
  const playhead = useEnginePlayhead();

  const [tab, setTab] = useState<AnalysisTab>(defaultTab);
  const [spectrumMode, setSpectrumMode] = useState<"live" | "offline">("live");
  const [targetIufs, setTargetIufs] = useState<number>(-14);

  const live = useLiveMeters(clipId);
  const offline = useOfflineAnalysis(nativePath);

  const corrPct = live.correlation !== null
    ? Math.max(0, Math.min(100, ((live.correlation + 1) / 2) * 100))
    : null;
  const liveWidthPct = live.stereoWidth !== null
    ? Math.max(0, Math.min(100, live.stereoWidth * 100))
    : null;
  const liveBalance =
    live.leftRmsDb !== null && live.rightRmsDb !== null
      ? (() => {
          const l = Math.pow(10, live.leftRmsDb / 20);
          const r = Math.pow(10, live.rightRmsDb / 20);
          return l + r > 1e-9 ? (r - l) / (r + l) : 0;
        })()
      : null;

  const tabs: Array<{ id: AnalysisTab; label: string; icon: React.ReactNode }> = [
    { id: "monitoring", label: "Monitoring", icon: <Radio className="w-3 h-3" /> },
    { id: "spectral", label: "Spectral", icon: <FileAudio2 className="w-3 h-3" /> },
    { id: "loudness", label: "Loudness", icon: <Gauge className="w-3 h-3" /> },
    { id: "waveform", label: "Waveform", icon: <AudioWaveform className="w-3 h-3" /> },
  ];

  return (
    <div className="h-full flex flex-col min-h-0 bg-[#0C0E14]">
      {/* Tab bar */}
      <div className="h-7 flex-none flex items-center justify-between px-2 border-b border-border/30 bg-[#0E1015] gap-2">
        <div className="flex items-center gap-0.5">
          {tabs.map((t) => (
            <button
              key={t.id}
              onClick={() => setTab(t.id)}
              className={cn(
                "h-5 px-2 rounded flex items-center gap-1 text-[9px] font-medium transition-colors",
                tab === t.id
                  ? "bg-[#A78BFA]/20 text-[#A78BFA]"
                  : "text-muted-foreground hover:text-foreground",
              )}
            >
              {t.icon}
              {t.label}
            </button>
          ))}
        </div>
        <Badge live={tab === "monitoring" || tab === "waveform"} />
      </div>

      <div className="flex-1 min-h-0 overflow-hidden p-1.5">
        {tab === "monitoring" && (
          <ResizablePanelGroup
            direction="horizontal"
            className="h-full min-h-0"
            autoSaveId="octavius-analysis-monitoring"
          >
            {/* Peak / RMS */}
            <ResizablePanel id="an-peak" order={1} defaultSize={26} minSize={16} className="min-w-[150px]">
            <div className="h-full bg-[#090B0F] border border-white/8 rounded p-1.5 flex flex-col items-center min-h-0">
              <div className="text-[7px] uppercase tracking-widest text-muted-foreground/60 w-full text-center flex items-center justify-between">
                <span>Peak · RMS</span>
                <span className="font-mono text-[#A78BFA]/70">{fmt(live.rmsDb, 0)} rms</span>
              </div>
              <div className="flex items-center gap-1.5 flex-1 py-1 min-h-0">
                <div className="flex flex-col justify-between text-[6.5px] text-white/30 h-full text-right pr-0.5 font-mono">
                  <span>0</span><span>-6</span><span>-12</span><span>-18</span><span>-24</span><span>-36</span><span>-48</span><span>-60</span>
                </div>
                {[live.leftDb, live.rightDb].map((db, i) => (
                  <div key={i} className="w-3 h-full bg-[#07080B] rounded-sm border border-white/10 overflow-hidden flex flex-col justify-end">
                    <div
                      className="w-full bg-gradient-to-t from-[#22C55E] via-[#EAB308] to-[#EF4444] transition-[height] duration-75"
                      style={{ height: `${dbToHeight(db)}%` }}
                    />
                  </div>
                ))}
                <div className="flex flex-col justify-between text-[6.5px] text-white/40 h-full pl-0.5 font-mono">
                  <span>L</span><span>R</span>
                </div>
              </div>
            </div>
            </ResizablePanel>

            <ResizableHandle className="bg-white/5 w-1 hover:bg-[#A78BFA]/40 transition-colors cursor-col-resize" />

            {/* Stereo field — correlation / width / balance (all live tap) */}
            <ResizablePanel id="an-stereo" order={2} defaultSize={34} minSize={20} className="min-w-[170px]">
            <div className="h-full bg-[#090B0F] border border-white/8 rounded p-1.5 flex flex-col gap-1 min-h-0">
              <div className="flex items-center justify-between text-[7px] uppercase tracking-widest text-muted-foreground/60">
                <span>Stereo Field</span>
                <span className="text-[#C084FC] normal-case tracking-normal">live tap</span>
              </div>
              {/* Correlation */}
              <div>
                <div className="flex items-center justify-between text-[6.5px] text-muted-foreground/60 mb-0.5">
                  <span>Correlation</span>
                  <span className="font-mono text-[#C084FC]">
                    {live.correlation !== null ? `${live.correlation >= 0 ? "+" : ""}${live.correlation.toFixed(2)}` : "—"}
                  </span>
                </div>
                <div className="relative h-3.5 bg-[#07080A] border border-white/10 rounded overflow-hidden">
                  <div className="absolute inset-y-0 left-1/2 w-px bg-white/15" />
                  {corrPct !== null && (
                    <div
                      className={cn(
                        "absolute top-[3px] bottom-[3px] w-2 rounded-sm transition-[left] duration-75",
                        live.correlation !== null && live.correlation < -0.15 ? "bg-red-400" : live.correlation !== null && live.correlation < 0.15 ? "bg-amber-400" : "bg-emerald-400/80",
                      )}
                      style={{ left: `calc(${corrPct}% - 4px)` }}
                    />
                  )}
                </div>
                <div className="flex justify-between text-[6px] text-white/25 font-mono mt-0.5"><span>-1</span><span>0</span><span>+1</span></div>
              </div>
              {/* Width */}
              <div>
                <div className="flex items-center justify-between text-[6.5px] text-muted-foreground/60 mb-0.5">
                  <span>Width</span>
                  <span className="font-mono text-[#C084FC]">{live.stereoWidth !== null ? live.stereoWidth.toFixed(2) : "—"}</span>
                </div>
                <div className="relative h-3.5 bg-[#07080A] border border-white/10 rounded overflow-hidden">
                  {liveWidthPct !== null && (
                    <div className="absolute inset-y-[3px] left-[3px] rounded-sm bg-gradient-to-r from-emerald-400/80 via-amber-400/80 to-red-400/80 transition-[width] duration-75" style={{ width: `calc(${liveWidthPct}% - 6px)` }} />
                  )}
                  <div className="absolute inset-y-0 left-1/2 w-px bg-white/20" title="0.5 = hard-panned extreme" />
                </div>
                <div className="flex justify-between text-[6px] text-white/25 font-mono mt-0.5"><span>0 mono</span><span>0.5</span><span>1 anti</span></div>
              </div>
              {/* Balance (live, RMS-derived) */}
              <div>
                <div className="flex items-center justify-between text-[6.5px] text-muted-foreground/60 mb-0.5">
                  <span>Balance</span>
                  <span className="font-mono text-[#C084FC]">{liveBalance !== null ? (liveBalance >= 0 ? `R${Math.abs(liveBalance).toFixed(2)}` : `L${Math.abs(liveBalance).toFixed(2)}`) : "—"}</span>
                </div>
                <div className="relative h-3.5 bg-[#07080A] border border-white/10 rounded overflow-hidden">
                  <div className="absolute inset-y-0 left-1/2 w-px bg-white/15" />
                  {liveBalance !== null && (
                    <div
                      className="absolute top-[3px] bottom-[3px] rounded-sm bg-[#A855F7] transition-all duration-75"
                      style={liveBalance >= 0
                        ? { left: "50%", width: `${Math.min(50, liveBalance * 50)}%` }
                        : { right: "50%", width: `${Math.min(50, -liveBalance * 50)}%` }}
                    />
                  )}
                </div>
                <div className="flex justify-between text-[6px] text-white/25 font-mono mt-0.5"><span>L</span><span>C</span><span>R</span></div>
              </div>
              <div className="mt-auto border-t border-white/5 pt-1 text-[7.5px] text-muted-foreground/70 space-y-0.5">
                <div className="flex justify-between"><span>Correlation (file)</span><span className="font-mono text-foreground/80">{fmt(offline.report?.correlation, 2)}</span></div>
                <div className="flex justify-between"><span>Width (file)</span><span className="font-mono text-foreground/80">{fmt(offline.report?.width, 2)}</span></div>
                <div className="flex justify-between"><span>Balance (file)</span><span className="font-mono text-foreground/80">{fmt(offline.report?.balance, 2)}</span></div>
              </div>
            </div>
            </ResizablePanel>

            <ResizableHandle className="bg-white/5 w-1 hover:bg-[#A78BFA]/40 transition-colors cursor-col-resize" />

            {/* Vectorscope + phase */}
            <ResizablePanel id="an-scopes" order={3} defaultSize={40} minSize={24} className="min-w-[190px]">
            <div className="h-full bg-[#090B0F] border border-white/8 rounded p-1 flex flex-col items-center min-h-0">
              <div className="text-[7px] uppercase tracking-widest text-muted-foreground/60 w-full flex items-center justify-between">
                <span>Vectorscope · Phase</span>
                <span className="text-emerald-400/80 normal-case tracking-normal">● live tap</span>
              </div>
              <div className="flex-1 min-h-0 w-full flex items-center justify-center gap-1">
                {clipId ? (
                  <>
                    <VectorscopeGraph clipId={clipId} height={120} />
                    <PhaseScopeGraph clipId={clipId} height={120} />
                  </>
                ) : (
                  <span className="text-[9px] text-muted-foreground/50">Select an audio clip</span>
                )}
              </div>
            </div>
            </ResizablePanel>
          </ResizablePanelGroup>
        )}

        {tab === "spectral" && (
          <div className="h-full flex flex-col min-h-0 bg-[#090B0F] border border-white/8 rounded p-1.5 gap-1">
            <div className="flex items-center justify-between flex-none">
              <span className="text-[7px] uppercase tracking-widest text-muted-foreground/60">Spectrum · FFT 4096 @ playhead</span>
              <div className="flex items-center gap-1">
                {(["live", "offline"] as const).map((m) => (
                  <button
                    key={m}
                    onClick={() => setSpectrumMode(m)}
                    className={cn(
                      "h-5 px-2 rounded text-[8px] font-semibold uppercase tracking-wider border",
                      spectrumMode === m
                        ? "bg-[#A78BFA]/20 text-[#A78BFA] border-[#A78BFA]/40"
                        : "text-muted-foreground border-transparent hover:bg-white/5",
                    )}
                  >
                    {m}
                  </button>
                ))}
              </div>
            </div>
            <div className="flex-1 min-h-0">
              {spectrumMode === "live" ? (
                <SpectrumBars values={live.spectrum} binHz={live.spectrumBinHz} placeholder={clipId ? "LIVE TAP · WAITING FOR PLAYBACK" : "NO CLIP SELECTED"} />
              ) : (
                <SpectrumBars values={offline.report?.spectrum?.magnitudeDb ?? null} binHz={offline.report?.spectrum?.binHz ?? null} placeholder={offline.busy ? "MEASURING…" : offline.error ?? "NO OFFLINE SPECTRUM"} />
              )}
            </div>
            <p className="text-[7px] text-muted-foreground/55 flex-none">
              {spectrumMode === "live"
                ? "Post-rack magnitude at the session cursor. Log-frequency axis, −90…−25 dB."
                : `File measurement at the playhead (${fmt((playhead / 1000) || 0, 2, "s")}s). Runs through the same native analyzer as Loudness.`}
            </p>
          </div>
        )}

        {tab === "loudness" && (
          <div className="h-full flex min-h-0 gap-1.5">
            <div className="flex-1 bg-[#090B0F] border border-white/8 rounded p-2 flex flex-col min-w-0">
              <div className="flex items-center justify-between">
                <span className="text-[8px] uppercase tracking-widest text-muted-foreground/60">Integrated Loudness · BS.1770</span>
                <button
                  onClick={() => void offline.measure()}
                  disabled={offline.busy || !nativePath}
                  className="h-5 px-2 rounded text-[8px] font-semibold uppercase tracking-wider border border-[#A78BFA]/30 text-[#A78BFA] hover:bg-[#A78BFA]/15 disabled:opacity-30"
                >
                  {offline.busy ? "Measuring…" : "Re-analyze"}
                </button>
              </div>
              <div className="text-[#C084FC] text-3xl font-bold tracking-tight mt-1.5 font-mono" style={{ fontVariantNumeric: "tabular-nums" }}>
                {offline.busy ? "——" : offline.report?.integratedLufs != null ? `${offline.report.integratedLufs.toFixed(1)} LUFS` : "—"}
              </div>
              <div className="mt-1.5">
                <select
                  value={targetIufs}
                  onChange={(e) => setTargetIufs(Number(e.target.value))}
                  className="h-6 bg-[#171920] border border-white/10 rounded px-1.5 text-[9px] text-foreground focus:outline-none"
                  aria-label="Loudness target"
                >
                  {LOUDNESS_TARGETS.map((t) => (
                    <option key={t.value} value={t.value}>{t.label}</option>
                  ))}
                </select>
                {offline.report?.integratedLufs != null && (
                  <span className={cn(
                    "ml-2 text-[9px] font-mono",
                    Math.abs(offline.report.integratedLufs - targetIufs) <= 0.5 ? "text-emerald-400" : "text-amber-400",
                  )}>
                    {offline.report.integratedLufs - targetIufs >= 0 ? "+" : ""}{(offline.report.integratedLufs - targetIufs).toFixed(1)} vs target
                  </span>
                )}
              </div>
              <div className="grid grid-cols-3 gap-x-3 gap-y-1.5 text-[9px] text-muted-foreground/80 border-t border-white/5 pt-1.5 mt-2">
                <div className="flex justify-between gap-1"><span>Short-term</span><span className="text-foreground font-mono">{fmt(offline.report?.shortTermLufs, 1)}</span></div>
                <div className="flex justify-between gap-1"><span>Momentary</span><span className="text-foreground font-mono">{fmt(offline.report?.momentaryLufs, 1)}</span></div>
                <div className="flex justify-between gap-1"><span>True peak</span><span className="text-foreground font-mono">{fmt(offline.report?.truePeakDbtp, 1, " dBTP")}</span></div>
                <div className="flex justify-between gap-1"><span>LRA</span><span className="text-foreground font-mono">{fmt(offline.report?.lra, 1, " LU")}</span></div>
                <div className="flex justify-between gap-1"><span>Peak</span><span className="text-foreground font-mono">{fmt(offline.report?.peakDb, 1, " dB")}</span></div>
                <div className="flex justify-between gap-1"><span>Sample rate</span><span className="text-foreground font-mono">{fmt(offline.report?.sampleRate, 0, " Hz")}</span></div>
              </div>
              {offline.error && (
                <p className="mt-1.5 text-[8px] text-amber-400/90">{offline.error}</p>
              )}
            </div>
            <div className="w-40 flex-none bg-[#090B0F] border border-white/8 rounded p-2 hidden lg:flex flex-col text-[8px] text-muted-foreground/70 leading-snug">
              <p className="text-[7px] uppercase tracking-widest text-muted-foreground/60 mb-1">Reading the numbers</p>
              <p>Integrated is the gated whole-file loudness programs ship against.</p>
              <p className="mt-1">True peak catches inter-sample overs lossy codecs will clip.</p>
              <p className="mt-1">LRA &gt; 8 LU suggests mixed program dynamics.</p>
              <p className="mt-1 text-muted-foreground/45">Measurements are file-wide (selected clip source). Analysis of a subrange re-runs after Trim.</p>
            </div>
          </div>
        )}

        {tab === "waveform" && (
          <div className="h-full flex flex-col min-h-0 gap-1">
            <div className="flex-1 min-h-0 bg-[#090B0F] border border-white/8 rounded overflow-hidden relative">
              <LiveTrace wave={live.wave} hasSignal={live.hasSignal} />
            </div>
            <p className="text-[7px] text-muted-foreground/55 flex-none px-0.5">
              Live post-rack trace at the session cursor (SessionTap). Read-only monitoring.
            </p>
          </div>
        )}
      </div>
    </div>
  );
}
