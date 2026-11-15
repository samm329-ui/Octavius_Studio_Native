"use client";

/**
 * inspector-clip-tab.tsx — Clip tab of the inspector: clip gain, fades,
 * timing, source range and the clip's attached range effects.
 */

import React from "react";
import { Volume2, Ban } from "lucide-react";
import {
  updateClipProperties,
  updateDetails,
} from "../../engine/commands";
import { getClipRangeEffects } from "../../engine/range-effects";
import { isAudioClip } from "./use-workspace-track";
import type { Clip } from "../../engine/engine-core";

const fmtSecs = (ms: number) => `${(ms / 1000).toFixed(3)}s`;

export function ClipInspector({
  clip,
  dispatch,
}: {
  clip: Clip | null;
  dispatch: (cmd: any) => void;
}) {
  if (!clip) {
    return (
      <div className="p-4 text-center text-[10px] text-muted-foreground">
        Select an audio clip — its gain, fades, timing and source range open here.
      </div>
    );
  }
  // A selected clip with no audio channel is NOT an audio-processing target.
  if (!isAudioClip(clip)) {
    return (
      <div className="p-4 text-center space-y-2">
        <Ban className="w-6 h-6 mx-auto text-muted-foreground/40" aria-hidden />
        <p className="text-[11px] font-medium text-foreground">No audio component</p>
        <p className="text-[9.5px] text-muted-foreground max-w-[220px] mx-auto leading-snug">
          <span className="text-foreground/80">{clip.name || "This clip"}</span> is a
          video-only clip. Octavius audio processing acts on audio clips — and on
          video clips with a linked audio channel, whose level, fades and effects
          live on the same clip.
        </p>
      </div>
    );
  }
  const details = clip.details ?? {};
  const volumePct = Number(details.volume ?? 100);
  const fadeIn = Number(details.fadeInMs ?? 0);
  const fadeOut = Number(details.fadeOutMs ?? 0);
  const visible = Math.max(0, clip.display.to - clip.display.from);
  const rangeCount = getClipRangeEffects(clip).length;

  const setFade = (key: "fadeInMs" | "fadeOutMs", value: number) => {
    const clamped = Math.max(0, Math.min(5000, Math.round(value)));
    dispatch(updateDetails(clip.id, { [key]: clamped }));
  };

  return (
    <div className="p-2 space-y-3 text-[10px]">
      <div className="flex items-center gap-1.5">
        <Volume2 className="w-3.5 h-3.5 text-[#A78BFA]" />
        <input
          aria-label="Clip name"
          value={clip.name ?? ""}
          onChange={(e) => dispatch(updateClipProperties(clip.id, { name: e.target.value }))}
          className="flex-1 min-w-0 bg-[#171920] border border-white/8 rounded px-1.5 py-0.5 text-[10px] focus:outline-none focus:border-[#A78BFA]/40"
        />
        {clip.type !== "audio" && (
          <span
            className="flex-none h-4 px-1 rounded-sm bg-[#7DD3FC]/10 border border-[#7DD3FC]/30 text-[6.5px] font-mono text-[#7DD3FC] inline-flex items-center"
            title="Audio component of a video clip — editing here affects the linked audio only"
          >
            linked audio
          </span>
        )}
      </div>

      {/* Gain */}
      <div className="bg-[#0F1116] border border-white/5 rounded p-2">
        <div className="flex items-center justify-between">
          <span className="text-[8px] uppercase tracking-widest text-muted-foreground/60">Clip gain</span>
          <button
            type="button"
            onClick={() => dispatch(updateDetails(clip.id, { volume: 100 }))}
            className="text-[8px] text-muted-foreground/60 hover:text-foreground"
          >
            Reset to 100%
          </button>
        </div>
        <input
          type="range"
          min={0}
          max={200}
          step={1}
          value={volumePct}
          onChange={(e) => dispatch(updateDetails(clip.id, { volume: Number(e.target.value) }))}
          aria-label="Clip gain (percent)"
          className="w-full mt-1 accent-[#A78BFA]"
        />
        <div className="flex justify-between text-[8px] font-mono text-muted-foreground/70">
          <span>0%</span>
          <span className="text-foreground/90">{volumePct}%</span>
          <span>200%</span>
        </div>
      </div>

      {/* Fades */}
      <div className="bg-[#0F1116] border border-white/5 rounded p-2">
        <span className="text-[8px] uppercase tracking-widest text-muted-foreground/60">Fades</span>
        <div className="grid grid-cols-2 gap-1.5 mt-1">
          {([["fadeInMs", "Fade in", fadeIn], ["fadeOutMs", "Fade out", fadeOut]] as const).map(([key, label, value]) => (
            <label key={key} className="flex flex-col gap-0.5">
              <span className="text-[7.5px] text-muted-foreground/70">{label} · ms</span>
              <input
                type="number"
                min={0}
                max={5000}
                step={10}
                value={value}
                onChange={(e) => setFade(key, Number(e.target.value))}
                className="bg-[#171920] border border-white/8 rounded px-1.5 py-1 text-[9px] font-mono focus:outline-none focus:border-[#A78BFA]/40"
              />
            </label>
          ))}
        </div>
        <p className="text-[7px] text-muted-foreground/50 mt-1">Skewed edges are not faked — these are the exact fade ramps the renderer applies.</p>
      </div>

      {/* Timing + source */}
      <div className="bg-[#0F1116] border border-white/5 rounded p-2 space-y-1">
        <span className="text-[8px] uppercase tracking-widest text-muted-foreground/60">Timing &amp; source</span>
        {[
          ["Timeline", `${fmtSecs(clip.display.from)} → ${fmtSecs(clip.display.to)}  (${fmtSecs(visible)})`],
          ["Source", `${fmtSecs(clip.trim.from)} → ${fmtSecs(clip.trim.to)}`],
          ["Type", String(clip.type ?? "audio")],
          ["Range effects", `${rangeCount} attached`],
        ].map(([k, v]) => (
          <div key={k} className="flex justify-between gap-2 text-[9px] border-b border-white/5 pb-0.5 last:border-b-0">
            <span className="text-muted-foreground/70">{k}</span>
            <span className="font-mono text-foreground/85 text-right">{v}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
