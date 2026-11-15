"use client";

/**
 * analysis-spectrum.tsx — Spectrum module (bottom analysis grid).
 *
 * Offline (default): full-file FFT at the file's midpoint via the shared
 * native analyzer (4096-pt). Live: post-rack session-tap spectrum, updated
 * during playback. Both modes show real data — the live mode idles on a
 * labeled waiting state when the transport is stopped.
 */

import React, { useState } from "react";
import { cn } from "@/lib/utils";
import { resolveClipNativePath } from "../../engine/silence-native";
import { SpectrumBars } from "./analysis-canvas";
import { useLiveMeters, useOfflineAnalysis } from "./analysis-measure";
import type { Clip } from "../../engine/engine-core";

export function SpectrumModule({ clip }: { clip: Clip | null }) {
  const clipId = clip?.id ?? null;
  const nativePath = clip ? resolveClipNativePath(clip) : null;
  const [mode, setMode] = useState<"live" | "offline">("offline");

  const live = useLiveMeters(clipId);
  const offline = useOfflineAnalysis(nativePath);

  return (
    <div className="h-full min-h-0 flex flex-col bg-[#090A13] select-none">
      <div className="flex-1 min-h-0 p-1">
        <SpectrumBars
          values={mode === "live" ? live.spectrum : offline.report?.spectrum?.magnitudeDb ?? null}
          binHz={mode === "live" ? live.spectrumBinHz : offline.report?.spectrum?.binHz ?? null}
          placeholder={
            mode === "live"
              ? clipId
                ? "LIVE TAP · WAITING FOR PLAYBACK"
                : "NO CLIP SELECTED"
              : offline.busy
                ? "MEASURING…"
                : offline.error ?? "NO OFFLINE SPECTRUM"
          }
        />
      </div>
      <div className="flex-none h-5 flex items-center gap-1 px-1.5 border-t border-white/5">
        <div className="flex items-center gap-0.5">
          {(["live", "offline"] as const).map((m) => (
            <button
              key={m}
              type="button"
              onClick={() => setMode(m)}
              className={cn(
                "h-4 px-1.5 rounded-sm text-[6.5px] font-bold uppercase tracking-wider border",
                mode === m
                  ? "bg-[#A78BFA]/20 text-[#A78BFA] border-[#A78BFA]/40"
                  : "text-muted-foreground/55 border-transparent hover:bg-white/5",
              )}
            >
              {m}
            </button>
          ))}
        </div>
        <span className="ml-auto text-[6px] text-muted-foreground/50 font-mono tabular-nums">
          {mode === "live" ? "post-rack tap" : "FFT · file midpoint"} · 20 Hz–20 kHz log
        </span>
      </div>
    </div>
  );
}
