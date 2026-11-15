"use client";

/**
 * analysis-output.tsx — Output module (bottom analysis grid).
 *
 * What the program is ACTUALLY delivering at the output:
 *   L/R post-master meters (mix tap — every upstream processor included),
 *   Integrated LUFS / Short-term LUFS / True Peak from the shared
 *   offline measurement of the selected clip (one analysis, cached),
 *   correlation + stereo width from the same offline report.
 *
 * Idle/meter-dark states say so; nothing is invented. Correlation is
 * unavailable at the post-master tap, so both correlation and width come
 * from the labeled FILE measurement rather than being silently re-scoped.
 */

import React, { useEffect, useState } from "react";
import { cn } from "@/lib/utils";
import {
  pollNativeMeter,
  meterDbToUnit,
  type NativeMeterFrame,
} from "../../player/lib/native-meter-tick";
import { resolveClipNativePath } from "../../engine/silence-native";
import { useOfflineAnalysis } from "./analysis-measure";
import type { Clip } from "../../engine/engine-core";

const fmt = (v: number | null | undefined, digits = 1): string =>
  v == null || !Number.isFinite(v) ? "—" : v.toFixed(digits);

function OutBar({ peakDb, rmsDb, label }: { peakDb: number | null; rmsDb: number | null; label: string }) {
  const peak = meterDbToUnit(peakDb ?? -Infinity);
  const rms = meterDbToUnit(rmsDb ?? -Infinity);
  const hot = peak > 0.97;
  return (
    <div className="flex flex-col items-center gap-0.5 h-full min-h-0 w-7">
      <div className="relative flex-1 min-h-0 w-full rounded-[3px] bg-white/5 overflow-hidden">
        <div
          className={cn(
            "absolute bottom-0 left-0 right-0",
            hot ? "bg-red-500" : peak > 0.83 ? "bg-amber-400" : "bg-emerald-400/80",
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
      <span className="text-[7px] font-mono text-muted-foreground/60">{label}</span>
    </div>
  );
}

export function OutputModule({ clip }: { clip: Clip | null }) {
  const [meter, setMeter] = useState<NativeMeterFrame | null>(null);

  useEffect(() => {
    let alive = true;
    let raf = 0;
    let last = 0;
    const loop = (now: number) => {
      if (!alive) return;
      if (now - last >= 66) {
        last = now;
        void pollNativeMeter().then((f) => {
          if (alive && f) setMeter(f);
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

  const nativePath = clip ? resolveClipNativePath(clip) : null;
  const offline = useOfflineAnalysis(nativePath);

  const stat = (label: string, value: string, accent = false) => (
    <div className="flex items-baseline justify-between gap-1 border-b border-white/5 pb-0.5 last:border-b-0">
      <span className="text-[6px] uppercase tracking-widest text-muted-foreground/60 whitespace-nowrap">
        {label}
      </span>
      <span className={cn("text-[8px] font-mono tabular-nums text-right", accent ? "text-[#C4B5FD]" : "text-foreground/85")}>
        {value}
      </span>
    </div>
  );

  return (
    <div className="h-full min-h-0 flex flex-col bg-[#090A13] select-none">
      <div className="flex-1 min-h-0 flex gap-1.5 p-1.5">
        {/* Post-master bars */}
        <div className="flex-none flex items-stretch gap-1">
          <OutBar peakDb={meter?.leftPeakDb ?? null} rmsDb={meter?.leftRmsDb ?? null} label="L" />
          <OutBar peakDb={meter?.rightPeakDb ?? null} rmsDb={meter?.rightRmsDb ?? null} label="R" />
        </div>
        {/* Stats — file measurement, explicitly labeled */}
        <div className="flex-1 min-w-0 flex flex-col justify-between gap-0.5 py-0.5">
          {stat(
            "LUFS-I",
            offline.busy ? "…" : offline.report?.integratedLufs != null ? `${fmt(offline.report.integratedLufs)} LUFS` : "—",
            true,
          )}
          {stat(
            "LUFS-S",
            offline.busy ? "…" : offline.report?.shortTermLufs != null ? `${fmt(offline.report.shortTermLufs)} LUFS` : "—",
          )}
          {stat(
            "dBTP",
            offline.busy ? "…" : offline.report?.truePeakDbtp != null ? `${fmt(offline.report.truePeakDbtp)} dBTP` : "—",
          )}
          {stat(
            "Corr",
            offline.busy ? "…" : offline.report?.correlation != null
              ? `${offline.report.correlation >= 0 ? "+" : ""}${fmt(offline.report.correlation, 2)}`
              : "—",
          )}
          {stat(
            "Width",
            offline.busy ? "…" : offline.report?.width != null ? fmt(offline.report.width, 2) : "—",
          )}
        </div>
      </div>
      <div className="flex-none h-5 flex items-center justify-between gap-1 px-2 border-t border-white/5 text-[6px] text-muted-foreground/55">
        <span className="truncate" title="Meters: post-master mix. LUFS/TP/Corr/Width: full-file measurement of the selected clip.">
          meters: post-master · LUFS: file
        </span>
        <span className="flex-none font-mono">{meter ? "LIVE" : "idle"}</span>
      </div>
    </div>
  );
}
