"use client";

/**
 * channel-strip.tsx — Channel tab of the inspector.
 *
 * What this build genuinely supports, end-to-end:
 *   Track Gain  — the track-chain `amplify-gain` slot (post-mix, pre-bus).
 *                 One undo entry per gesture, live mailbox playback and
 *                 export parity, works on an empty track. Clips keep their
 *                 own per-clip gain on top — this never rewrites them.
 *   Pan         — the track-chain `stereo-tools` slot (equal-power pan,
 *                 −100…+100), the same instance the console Stereo rotary
 *                 and the mixer strips read.
 *   Mute / Solo — real native track flags (UPDATE_TRACK), honored in
 *                 playback, export and prepare-dry-clip; mute always wins.
 *   Lock        — real track flag (timeline edits).
 *   Format      — display only.
 *
 * Explicitly NOT built (and not faked): sends, sub-mixes, bus routing — the
 * routing architecture is a single additive stereo bus by design; those need
 * a track-level mixer model in the native plan, not more UI.
 */

import React, { useEffect, useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import { Volume2, VolumeX, Lock, Unlock, ArrowRight, AlertCircle } from "lucide-react";
import { Slider } from "@/components/ui/slider";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { selectAllClips } from "../../engine/selectors";
import { useWorkspaceTrack, useOrderedAudioTracks } from "./use-workspace-track";
import { updateTrack } from "../../engine/commands";
import { beginEffectDrag, endEffectDrag, tickEffectDrag } from "../../player/effect-drag";
import {
  ensureTrackSlot,
  setTrackEffectParam,
  getTrackSlotParam,
} from "../../engine/audio-track-ops";
import { ProfessionalRotaryControl } from "../components/audio-fx/rotary-control";

export function ChannelStrip() {
  const dispatch = useEngineDispatch();
  const allClips = useEngineSelector(selectAllClips);
  const { track } = useWorkspaceTrack();
  const audioTracks = useOrderedAudioTracks();

  const trackAudioClips = useMemo(
    () =>
      track
        ? allClips.filter(
            (c) => c.trackId === track.id && (c.type === "audio" || (c.details as any)?.hasAudio),
          )
        : [],
    [track, allClips],
  );

  const chain = track?.appliedEffects ?? [];
  const gainDb = getTrackSlotParam(chain, "amplify-gain", "gainDb") ?? 0;
  const pan = getTrackSlotParam(chain, "stereo-tools", "pan") ?? 0; // −100…+100

  const [nameDraft, setNameDraft] = useState(track?.name ?? "");
  const [nameEditing, setNameEditing] = useState(false);

  useEffect(() => {
    setNameDraft(track?.name ?? "");
    setNameEditing(false);
  }, [track?.id]);

  if (!track) {
    return (
      <div className="p-3 text-[10px] text-muted-foreground text-center">
        No audio track in this project.
      </div>
    );
  }

  const setGain = (v: number) => {
    const s = ensureTrackSlot(track.id, "amplify-gain");
    setTrackEffectParam(track.id, s.effect.id, "gainDb", Math.round(v * 10) / 10);
  };
  const setPan = (v: number) => {
    const s = ensureTrackSlot(track.id, "stereo-tools");
    setTrackEffectParam(track.id, s.effect.id, "pan", Math.max(-100, Math.min(100, Math.round(v))));
  };

  const stripIndex = audioTracks.findIndex((t) => t.id === track.id);
  const stripLabel = stripIndex >= 0 ? `A${stripIndex + 1}` : "A?";

  const commitName = () => {
    setNameEditing(false);
    const trimmed = nameDraft.trim();
    if (trimmed && trimmed !== track.name) {
      dispatch(updateTrack(track.id, { name: trimmed }));
    }
  };

  return (
    <div className="p-2 space-y-2 text-[10px]">
      {/* Track identity */}
      <div className="flex items-center gap-1.5">
        <div className="w-8 h-7 rounded bg-[#A78BFA]/15 border border-[#A78BFA]/30 flex items-center justify-center text-[10px] font-black tabular-nums text-[#A78BFA]">
          {stripLabel}
        </div>
        <div className="flex-1 min-w-0">
          {nameEditing ? (
            <input
              autoFocus
              value={nameDraft}
              onChange={(e) => setNameDraft(e.target.value)}
              onBlur={commitName}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitName();
                if (e.key === "Escape") setNameEditing(false);
              }}
              className="w-full bg-[#171920] border border-[#A78BFA]/40 rounded px-1.5 py-0.5 text-[10px] focus:outline-none"
            />
          ) : (
            <button
              type="button"
              onClick={() => {
                setNameDraft(track.name ?? "");
                setNameEditing(true);
              }}
              title="Rename track"
              className="text-left text-[11px] font-semibold text-foreground hover:text-[#C4B5FD] truncate w-full"
            >
              {track.name || "Audio Track"}
            </button>
          )}
          <div className="text-[8px] text-muted-foreground/70">
            {(track.format ?? "stereo").toUpperCase()} · {trackAudioClips.length} clip{trackAudioClips.length === 1 ? "" : "s"}
          </div>
        </div>
        <button
          type="button"
          onClick={() => dispatch(updateTrack(track.id, { muted: !track.muted }))}
          title={track.muted ? "Unmute track" : "Mute track"}
          aria-pressed={!!track.muted}
          className={cn(
            "w-7 h-7 rounded flex items-center justify-center border transition-colors",
            track.muted
              ? "bg-amber-400/15 text-amber-400 border-amber-400/40"
              : "text-muted-foreground border-transparent hover:bg-white/5",
          )}
        >
          {track.muted ? <VolumeX className="w-3.5 h-3.5" /> : <Volume2 className="w-3.5 h-3.5" />}
        </button>
        <button
          type="button"
          onClick={() => dispatch(updateTrack(track.id, { solo: !track.solo }))}
          title={track.solo ? "Unsolo track" : "Solo track"}
          aria-pressed={!!track.solo}
          className={cn(
            "w-7 h-7 rounded flex items-center justify-center border text-[10px] font-bold transition-colors",
            track.solo
              ? "bg-[#A78BFA]/15 text-[#A78BFA] border-[#A78BFA]/40"
              : "text-muted-foreground border-transparent hover:bg-white/5",
          )}
        >
          S
        </button>
        <button
          type="button"
          onClick={() => dispatch(updateTrack(track.id, { locked: !track.locked }))}
          title={track.locked ? "Unlock track" : "Lock track"}
          aria-pressed={!!track.locked}
          className={cn(
            "w-7 h-7 rounded flex items-center justify-center border transition-colors",
            track.locked
              ? "bg-[#A78BFA]/15 text-[#A78BFA] border-[#A78BFA]/40"
              : "text-muted-foreground border-transparent hover:bg-white/5",
          )}
        >
          {track.locked ? <Lock className="w-3.5 h-3.5" /> : <Unlock className="w-3.5 h-3.5" />}
        </button>
      </div>

      {/* Gain + Pan — track-chain slots (post-mix, pre-bus) */}
      <div className="flex gap-2 bg-[#0F1116] border border-white/5 rounded p-2">
        <div className="flex flex-col items-center gap-1 flex-none">
          <span className="text-[7px] uppercase tracking-widest text-muted-foreground/60">Gain</span>
          <Slider
            orientation="vertical"
            min={-24}
            max={24}
            step={0.5}
            value={[gainDb]}
            onPointerDown={() => beginEffectDrag()}
            onValueChange={([v]) => {
              tickEffectDrag();
              setGain(v);
            }}
            onValueCommit={() => endEffectDrag("Track gain")}
            onDoubleClick={() => setGain(0)}
            className="h-28"
            aria-label="Track gain (track-chain output gain)"
          />
          <span className="text-[8px] font-mono text-foreground/85" style={{ fontVariantNumeric: "tabular-nums" }}>
            {gainDb >= 0 ? "+" : ""}{gainDb.toFixed(1)} dB
          </span>
        </div>
        <div className="flex flex-col items-center justify-center gap-1 flex-1 border-l border-white/5 pl-2">
          <span className="text-[7px] uppercase tracking-widest text-muted-foreground/60">Pan</span>
          <ProfessionalRotaryControl
            label="Pan"
            value={pan}
            defaultValue={0}
            min={-100}
            max={100}
            step={1}
            size="regular"
            bipolar
            onChange={setPan}
            onGestureBegin={beginEffectDrag}
            onGestureEnd={() => endEffectDrag("Track pan")}
            formatValue={(v) =>
              Math.abs(v) < 1 ? "C" : v < 0 ? `L${Math.round(-v)}` : `R${Math.round(v)}`
            }
          />
          <button
            type="button"
            onClick={() => setPan(0)}
            className="text-[7.5px] text-muted-foreground/60 hover:text-foreground"
          >
            Center
          </button>
        </div>
      </div>
      <p className="text-[7px] text-muted-foreground/55 leading-snug">
        Gain and pan write the track&rsquo;s insert chain (post-mix, pre-bus) — one undo entry per
        gesture, export-parity. Clips keep their own volume and pan automation, composing on top.
      </p>

      {/* Aux sends — explicitly unsupported; solo is built */}
      <div className="flex items-start gap-1.5 rounded border border-white/5 bg-white/[0.02] px-2 py-1.5">
        <AlertCircle className="w-3 h-3 text-muted-foreground/50 mt-0.5 shrink-0" />
        <p className="text-[7.5px] text-muted-foreground/65 leading-snug">
          Solo is built — a native track flag honored in playback and export (mute always wins).
          Aux sends, sub-mixes and bus routing are not part of this build — the engine mixes a
          single additive stereo bus; those need a track-level mixer model in the native plan.
        </p>
      </div>

      {/* Routing summary */}
      <div>
        <div className="text-[7px] uppercase tracking-widest text-muted-foreground/60 mb-1">Routing</div>
        <div className="space-y-0.5">
          {trackAudioClips.slice(0, 6).map((c) => (
            <div key={c.id} className="flex items-center justify-between gap-2 py-0.5 px-1.5 rounded bg-white/[0.03]">
              <span className="text-[8.5px] text-foreground/80 truncate">{c.name || "clip"}</span>
              <span className="flex items-center gap-1 text-[8px] text-[#A78BFA] shrink-0">
                <ArrowRight className="w-2.5 h-2.5 opacity-60" /> Stereo Bus
              </span>
            </div>
          ))}
          {trackAudioClips.length > 6 && (
            <p className="text-[7.5px] text-muted-foreground/55 px-1">+ {trackAudioClips.length - 6} more clips</p>
          )}
        </div>
      </div>
    </div>
  );
}
