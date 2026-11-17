/**
 * console-meters.tsx — Meters tab of the console bar.
 *
 * The selected channel's post-chain L/R output as large vertical meters
 * (per-track tap), its compressor GR if the slot exists, and the master
 * mix (post-master tap). Everything real — an idle session reads −∞.
 */

import React, { useEffect, useState } from "react";
import { cn } from "@/lib/utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { useWorkspaceTrack, useOrderedAudioTracks } from "./use-workspace-track";
import { useTrackTap } from "./use-track-tap";
import {
  pollNativeMeter,
  meterDbToUnit,
  type NativeMeterFrame,
} from "../../player/lib/native-meter-tick";

function BigMeter({ peakDb, rmsDb, label }: { peakDb: number | null; rmsDb: number | null; label: string }) {
  const peak = meterDbToUnit(peakDb ?? -Infinity);
  const rms = meterDbToUnit(rmsDb ?? -Infinity);
  const hot = peak > 0.97;
  return (
    <div className="flex flex-col items-center gap-1 h-full min-h-0">
      <div className="relative flex-1 min-h-0 w-10 rounded-[4px] bg-[#0D0E14] border border-[#20222D] overflow-hidden">
        <div
          className={cn(
            "absolute bottom-0 left-0 right-0",
            hot ? "bg-[#F06C72]" : peak > 0.83 ? "bg-[#E9B45B]" : "bg-[#55D6A0]",
          )}
          style={{ height: `${Math.max(0, Math.min(100, rms * 100))}%` }}
        />
        {peak > 0.004 && (
          <div
            className={cn("absolute left-0 right-0 h-[2px]", hot ? "bg-[#F06C72]" : "bg-[#E7E8EF]/60")}
            style={{ bottom: `calc(${Math.min(100, peak * 100)}% - 1px)` }}
          />
        )}
      </div>
      <span className="text-[10px] font-mono font-medium text-[#E7E8EF]">{label}</span>
      <span className="text-[8px] font-mono text-[#858A99]">
        {peakDb == null || !Number.isFinite(peakDb) ? "−∞" : peakDb.toFixed(1)}
      </span>
    </div>
  );
}

export function ConsoleMeters() {
  const { track, trackId } = useWorkspaceTrack();
  const audioTracks = useOrderedAudioTracks();
  const tap = useTrackTap(trackId, true);
  const state = useEngineSelector((s) => s);
  const chain = (track?.appliedEffects ?? []) as Array<{ id: string; kind: string }>;
  const compSlot = chain.find((e) => e.kind === "compressor") ?? null;
  const grDb = tap?.gr.find(([id]) => id === compSlot?.id)?.[1] ?? null;

  const stripIndex = trackId ? audioTracks.findIndex((t) => t.id === trackId) : -1;
  const label = stripIndex >= 0 ? `A${stripIndex + 1}` : "—";

  const [master, setMaster] = useState<NativeMeterFrame | null>(null);
  useEffect(() => {
    let alive = true;
    let raf = 0;
    let last = 0;
    const loop = (now: number) => {
      if (!alive) return;
      if (now - last >= 66) {
        last = now;
        void pollNativeMeter().then((f) => {
          if (alive && f) setMaster(f);
        });
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => {
      alive = false;
      cancelAnimationFrame(raf);
    };
  }, []);

  const block = (title: string, subtitle: string, peakL: number | null, peakR: number | null, rmsL: number | null, rmsR: number | null, accent?: boolean) => (
    <div className={cn(
      "flex-1 min-h-0 flex flex-col items-center rounded-[8px] border p-2 gap-2",
      accent ? "bg-[#1A1B26] border-[rgba(167,139,250,0.3)]" : "border-[#20222D] bg-[#181922]",
    )}>
      <div className="flex-none flex items-baseline gap-2">
        <span className={cn("text-[11px] font-semibold", accent ? "text-[#C4B5FD]" : "text-[#E7E8EF]")}>
          {title}
        </span>
        <span className="text-[9px] text-[#858A99] truncate max-w-[140px]" title={subtitle}>
          {subtitle}
        </span>
      </div>
      <div className="flex-1 min-h-0 flex items-stretch gap-2">
        <BigMeter peakDb={peakL} rmsDb={rmsL} label="L" />
        <BigMeter peakDb={peakR} rmsDb={rmsR} label="R" />
      </div>
    </div>
  );

  return (
    <div className="h-full min-h-0 flex flex-col bg-[#151720] select-none">
      <div className="flex-1 min-h-0 flex gap-2 p-2 overflow-x-auto custom-scrollbar">
        {block(label, track?.name ?? "no track", tap?.leftPeakDb ?? null, tap?.rightPeakDb ?? null, tap?.leftRmsDb ?? null, tap?.rightRmsDb ?? null)}
        {block("M1", "MASTER · post-master", master?.leftPeakDb ?? null, master?.rightPeakDb ?? null, master?.leftRmsDb ?? null, master?.rightRmsDb ?? null, true)}
      </div>
      <div className="flex-none h-6 flex items-center gap-3 px-3 border-t border-[#20222D] text-[9px] text-[#858A99]">
        <span className="">Post-chain · live tap</span>
        {compSlot && (
          <span className="font-mono">
            COMP GR <b className={cn(grDb != null && grDb < -0.5 ? "text-[#E9B45B]" : "text-[#A9ACB9]")}>{grDb == null ? "0.0" : grDb.toFixed(1)} dB</b>
          </span>
        )}
        <span className="ml-auto font-mono">{Object.keys(state.clips).length} clips in project</span>
      </div>
    </div>
  );
}
