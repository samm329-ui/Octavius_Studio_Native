/**
 * console-output.tsx — Out module of the Core Console: pure output metering.
 *
 * Tall L/R true-peak bars + peak/RMS readouts straight from the per-track
 * post-chain tap, plus Mute / Solo (real track flags). The track fader
 * lives on the mixer strip and the Channel inspector — one binding, not a
 * duplicated fader column here.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { Volume2, VolumeX } from "lucide-react";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { updateTrack } from "../../engine/commands";
import { useTrackTap } from "./use-track-tap";
import { meterDbToUnit } from "../../player/lib/native-meter-tick";

function PeakBar({ peakDb, rmsDb }: { peakDb: number | null; rmsDb: number | null }) {
  const peak = meterDbToUnit(peakDb ?? -Infinity);
  const rms = meterDbToUnit(rmsDb ?? -Infinity);
  const hot = peak > 0.97;
  const warm = peak > 0.83;
  return (
    <div className="relative flex-1 min-w-0 h-full rounded-[3px] bg-white/5 overflow-hidden">
      <div
        className={cn(
          "absolute bottom-0 left-0 right-0",
          hot ? "bg-red-500" : warm ? "bg-amber-400" : "bg-emerald-400/80",
        )}
        style={{ height: `${Math.max(0, Math.min(100, rms * 100))}%` }}
      />
      {peak > 0.004 && (
        <div
          className={cn("absolute left-0 right-0 h-[2px]", hot ? "bg-red-400" : "bg-white/55")}
          style={{ bottom: `calc(${Math.min(100, peak * 100)}% - 1px)` }}
        />
      )}
    </div>
  );
}

export function ConsoleOutput({ trackId }: { trackId: string | null }) {
  const dispatch = useEngineDispatch();
  const state = useEngineSelector((s) => s);
  const track = trackId ? state.tracks[trackId] : null;
  const tap = useTrackTap(trackId, true);

  if (!trackId || !track) {
    return (
      <div className="min-w-0 h-full flex items-center justify-center text-center p-2">
        <p className="text-[9px] text-muted-foreground/60">Select a track.</p>
      </div>
    );
  }

  const peakMax =
    tap && Number.isFinite(tap.leftPeakDb) && Number.isFinite(tap.rightPeakDb)
      ? Math.max(tap.leftPeakDb, tap.rightPeakDb)
      : null;
  const rmsMax =
    tap && Number.isFinite(tap.leftRmsDb) && Number.isFinite(tap.rightRmsDb)
      ? Math.max(tap.leftRmsDb, tap.rightRmsDb)
      : null;

  return (
    <div className="min-w-0 h-full flex flex-col bg-[#101218]">
      <div className="h-9 flex-none flex items-center justify-between px-1.5 border-b border-white/5">
        <span className="text-[8.5px] font-bold uppercase tracking-[0.22em] text-[#A78BFA]">Out</span>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => dispatch(updateTrack(trackId, { solo: !track.solo }))}
            title={track.solo ? "Unsolo track" : "Solo track"}
            aria-pressed={!!track.solo}
            className={cn(
              "w-6 h-4 rounded-sm text-[8px] font-bold flex items-center justify-center border transition-colors",
              track.solo
                ? "bg-[#A78BFA]/20 text-[#A78BFA] border-[#A78BFA]/50"
                : "text-muted-foreground/60 border-white/10 hover:text-[#A78BFA]",
            )}
          >
            S
          </button>
          <button
            type="button"
            onClick={() => dispatch(updateTrack(trackId, { muted: !track.muted }))}
            title={track.muted ? "Unmute track" : "Mute track"}
            aria-pressed={!!track.muted}
            className={cn(
              "w-6 h-4 rounded-sm flex items-center justify-center border transition-colors",
              track.muted
                ? "bg-amber-400/15 text-amber-400 border-amber-400/40"
                : "text-muted-foreground/60 border-white/10 hover:text-foreground",
            )}
          >
            {track.muted ? <VolumeX className="w-3 h-3" /> : <Volume2 className="w-3 h-3" />}
          </button>
        </div>
      </div>

      {/* Tall L/R meters */}
      <div className="flex-1 min-h-0 flex items-stretch gap-1 px-1.5 pt-1.5">
        <div className="flex flex-col items-center gap-0.5 flex-1 min-w-0">
          <PeakBar peakDb={tap?.leftPeakDb ?? null} rmsDb={tap?.leftRmsDb ?? null} />
          <span className="text-[6.5px] font-mono text-muted-foreground/60">L</span>
        </div>
        <div className="flex flex-col items-center gap-0.5 flex-1 min-w-0">
          <PeakBar peakDb={tap?.rightPeakDb ?? null} rmsDb={tap?.rightRmsDb ?? null} />
          <span className="text-[6.5px] font-mono text-muted-foreground/60">R</span>
        </div>
      </div>

      <div className="flex-none px-1.5 pb-1.5 pt-1 space-y-0.5">
        <div className="flex items-center justify-between">
          <span className="text-[6px] uppercase tracking-widest text-muted-foreground/55">Peak</span>
          <span className={cn(
            "text-[7px] font-mono tabular-nums",
            peakMax != null && peakMax > -0.1 ? "text-red-400" : "text-foreground/75",
          )}>
            {peakMax == null ? "−∞" : peakMax.toFixed(1)} dB
          </span>
        </div>
        <div className="flex items-center justify-between">
          <span className="text-[6px] uppercase tracking-widest text-muted-foreground/55">RMS</span>
          <span className="text-[7px] font-mono tabular-nums text-foreground/75">
            {rmsMax == null ? "−∞" : rmsMax.toFixed(1)} dB
          </span>
        </div>
      </div>
    </div>
  );
}
