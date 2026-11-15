"use client";

/**
 * inspector-project-tab.tsx — Project tab of the inspector.
 *
 * What the audio session actually is right now — read from engine state,
 * never invented: frame rate, track/clip counts, solo/mute status, master
 * output level (readout + reset-to-unity, same native binding as the
 * mixer's master strip). Whole-file loudness lives in Analysis; per-track
 * levels live on the strips. Nothing here duplicates the Console.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { Info, RotateCcw, Volume2 } from "lucide-react";
import {
  useEngineDispatch,
  useEngineSelector,
} from "../../engine/engine-provider";
import { selectOrderedTracks, selectAllClips, selectFps } from "../../engine/selectors";
import { setProjectMasterVolume } from "../../engine/commands";
import { nativeAudioTransport } from "../../bridge/native-audio-transport";
import { isAudioClip } from "./use-workspace-track";

const SAMPLE_RATE = 48000;

export function ProjectInspector() {
  const dispatch = useEngineDispatch();
  const fps = useEngineSelector(selectFps) || 30;
  const orderedTracks = useEngineSelector(selectOrderedTracks);
  const allClips = useEngineSelector(selectAllClips);
  const masterVolume = useEngineSelector((s) =>
    typeof s.masterVolume === "number" && Number.isFinite(s.masterVolume) ? s.masterVolume : 1,
  );
  const masterDb = 20 * Math.log10(Math.max(0.0001, masterVolume));

  const audioTracks = orderedTracks.filter((t) => t.type === "audio" || t.group === "audio");
  const audioClips = allClips.filter(isAudioClip);
  const soloed = audioTracks.filter((t) => t.solo);
  const muted = audioTracks.filter((t) => t.muted);

  const resetMaster = () => {
    dispatch(setProjectMasterVolume(1));
    void nativeAudioTransport.sessionSetVolume(1).catch(() => {});
  };

  const row = (label: string, value: React.ReactNode, hint?: string) => (
    <div className="flex items-baseline justify-between gap-2 border-b border-white/5 pb-1 last:border-b-0">
      <span className="text-[7px] uppercase tracking-widest text-muted-foreground/60" title={hint}>
        {label}
      </span>
      <span className="text-[9px] font-mono text-foreground/85 text-right">{value}</span>
    </div>
  );

  return (
    <div className="p-2 space-y-2 text-[10px]">
      <div className="bg-[#0F1116] border border-white/5 rounded p-2 space-y-1.5">
        <div className="flex items-center gap-1.5 pb-1 border-b border-white/5">
          <Volume2 className="w-3.5 h-3.5 text-[#A78BFA]" aria-hidden />
          <span className="text-[8px] font-bold uppercase tracking-[0.2em] text-[#A78BFA]">
            Audio Session
          </span>
        </div>
        {row("Sample rate", `${(SAMPLE_RATE / 1000).toFixed(1)} kHz`, "Fixed by the native session")}
        {row("Frame rate", `${fps} fps`)}
        {row("Audio tracks", `${audioTracks.length}`)}
        {row("Clips with audio", `${audioClips.length}`, "Audio clips + linked audio of video clips")}
        {row(
          "Solo active",
          soloed.length > 0 ? soloed.map((t) => t.name || "track").join(" · ") : "none",
          "Audible = soloed tracks only (mute wins)",
        )}
        {row(
          "Muted",
          muted.length > 0 ? muted.map((t) => t.name || "track").join(" · ") : "none",
        )}
      </div>

      {/* Master output — same binding as the mixer's M1 strip */}
      <div className="bg-[#0F1116] border border-white/5 rounded p-2">
        <div className="flex items-center justify-between">
          <span className="text-[8px] uppercase tracking-widest text-muted-foreground/60">
            Master output
          </span>
          <button
            type="button"
            onClick={resetMaster}
            disabled={Math.abs(masterDb) < 0.05}
            title="Reset master to unity gain (0.0 dB)"
            className="flex items-center gap-1 h-4 px-1.5 rounded-sm border border-white/10 text-[7px] font-semibold text-muted-foreground/70 hover:text-foreground disabled:opacity-30"
          >
            <RotateCcw className="w-2.5 h-2.5" />
            Reset
          </button>
        </div>
        <p
          className={cn(
            "mt-1 text-[15px] font-mono tabular-nums leading-none",
            Math.abs(masterDb) < 0.05 ? "text-foreground/85" : "text-[#C4B5FD]",
          )}
        >
          {masterDb >= 0 ? "+" : ""}
          {masterDb.toFixed(1)} <span className="text-[9px] text-muted-foreground/60">dB</span>
        </p>
        <p className="mt-1 text-[7px] text-muted-foreground/55 leading-snug">
          Bound to the persisted project master volume — playback and export apply it identically.
          The fader itself lives on the M1 strip in the mixer.
        </p>
      </div>

      <div className="flex items-start gap-1.5 rounded border border-white/5 bg-white/[0.02] px-2 py-1.5">
        <Info className="w-3 h-3 text-muted-foreground/50 mt-0.5 shrink-0" aria-hidden />
        <p className="text-[7.5px] text-muted-foreground/65 leading-snug">
          Loudness measurement (whole-file) and the live spectrum live in the Analysis dock —
          open it from the Utility bar below the insert chain.
        </p>
      </div>
    </div>
  );
}
