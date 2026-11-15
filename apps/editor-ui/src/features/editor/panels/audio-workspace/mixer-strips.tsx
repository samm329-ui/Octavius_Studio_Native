"use client";

/**
 * mixer-strips.tsx — the Mixer: a first-class, dedicated workspace dock.
 *
 * A real horizontal mixing console, not a status bar:
 *   per audio track — T# · name · format · insert indicators (one dot per
 *   insert; filled = active, hollow = bypassed) · Mute / Solo · pan rotary
 *   (the track chain's stereo-tools pan) · stereo peak/RMS meters (per-track
 *   post-chain tap) · a large vertical fader (the track chain's
 *   amplify-gain slot) · dB footer.
 *   MASTER — pinned to the right edge, full height: persisted
 *   project.masterVolume fader + post-master mix meters.
 *
 * Dock chrome: title bar with track count, drag-to-resize top edge
 * (120–340 px, persisted), collapse to title bar. Expanded by default.
 * Selecting any strip (or its Mute/Solo) pins it as the workspace's track
 * context — console, rack, inspector and strips all highlight the same A#.
 *
 * Meters and faders are engine truth. Buses / sends / submixes do not exist
 * in this engine and are not faked here.
 */

import React, { useEffect, useState } from "react";
import { cn } from "@/lib/utils";
import {
  Volume2,
  VolumeX,
  Sigma,
} from "lucide-react";
import { Slider } from "@/components/ui/slider";
import {
  useEngineDispatch,
  useEngineSelector,
} from "../../engine/engine-provider";
import { updateTrack, setProjectMasterVolume } from "../../engine/commands";
import type { Track } from "../../engine/engine-core";
import { nativeAudioTransport } from "../../bridge/native-audio-transport";
import {
  beginEffectDrag,
  endEffectDrag,
  tickEffectDrag,
} from "../../player/effect-drag";
import {
  ensureTrackSlot,
  setTrackEffectParam,
  getTrackSlotParam,
} from "../../engine/audio-track-ops";
import { ProfessionalRotaryControl } from "../components/audio-fx/rotary-control";
import {
  useAudioEditor,
} from "./audio-editor-store";
import { useOrderedAudioTracks, useWorkspaceTrack } from "./use-workspace-track";
import { useTrackTap } from "./use-track-tap";
import {
  meterDbToUnit,
  pollNativeMeter,
  type NativeMeterFrame,
} from "../../player/lib/native-meter-tick";

/** dBFS → unit 0..1 for meter bars (matches meterDbToUnit curve). */
function MeterBar({ peakDb, rmsDb }: { peakDb: number | null; rmsDb: number | null }) {
  const peak = meterDbToUnit(peakDb ?? -Infinity);
  const rms = meterDbToUnit(rmsDb ?? -Infinity);
  const hot = peak > 0.97;
  const warm = peak > 0.83;
  return (
    <div
      className="relative flex-1 min-w-0 h-full rounded-[3px] bg-white/5 overflow-hidden"
      role="meter"
      aria-valuemin={-60}
      aria-valuemax={0}
      aria-valuenow={Number.isFinite(peakDb ?? NaN) ? Math.round(peakDb as number) : -60}
    >
      {/* RMS body */}
      <div
        className={cn(
          "absolute bottom-0 left-0 right-0 rounded-[3px]",
          hot ? "bg-red-500" : warm ? "bg-amber-400" : "bg-emerald-400/80",
        )}
        style={{ height: `${Math.max(0, Math.min(100, rms * 100))}%` }}
      />
      {/* Peak tick */}
      {peak > 0.004 && (
        <div
          className={cn(
            "absolute left-0 right-0 h-[2px]",
            hot ? "bg-red-400" : "bg-white/55",
          )}
          style={{ bottom: `calc(${Math.min(100, peak * 100)}% - 1px)` }}
        />
      )}
    </div>
  );
}

function InsertDots({ chain }: { chain: NonNullable<Track["appliedEffects"]> }) {
  if (chain.length === 0) {
    return (
      <span className="text-[6px] uppercase tracking-wider text-muted-foreground/35 leading-none">
        no inserts
      </span>
    );
  }
  const names = chain
    .map((e) => e.kind.replace(/-/g, " ") + (e.enabled === false ? " (bypassed)" : ""))
    .join(" · ");
  return (
    <div className="flex items-center gap-[3px]" title={names} aria-label={`Inserts: ${names}`}>
      {chain.slice(0, 10).map((e, i) => (
        <span
          key={e.id ?? i}
          className={cn(
            "w-1.5 h-1.5 rounded-full border",
            e.enabled === false
              ? "border-white/20 bg-transparent"
              : "border-violet-400/70 bg-violet-400/80",
          )}
        />
      ))}
      {chain.length > 10 && (
        <span className="text-[6px] font-mono text-muted-foreground/50">+{chain.length - 10}</span>
      )}
    </div>
  );
}

function TrackStrip({
  track,
  index,
  selected,
}: {
  track: Track;
  index: number;
  selected: boolean;
}) {
  const dispatch = useEngineDispatch();
  const { store } = useAudioEditor();
  const chain = (track.appliedEffects ?? []) as NonNullable<Track["appliedEffects"]>;
  const tap = useTrackTap(track.id, true);

  const gainDb = getTrackSlotParam(chain, "amplify-gain", "gainDb") ?? 0;
  const pan = getTrackSlotParam(chain, "stereo-tools", "pan") ?? 0; // −100…+100

  const setGain = (db: number) => {
    const s = ensureTrackSlot(track.id, "amplify-gain");
    setTrackEffectParam(track.id, s.effect.id, "gainDb", Math.round(db * 10) / 10);
  };
  const setPan = (v: number) => {
    const s = ensureTrackSlot(track.id, "stereo-tools");
    setTrackEffectParam(
      track.id,
      s.effect.id,
      "pan",
      Math.max(-100, Math.min(100, Math.round(v))),
    );
  };

  const label = `A${index + 1}`;

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={() => store.setSelectedTrackId(track.id)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          store.setSelectedTrackId(track.id);
        }
      }}
      className={cn(
        "flex-none w-[84px] h-full flex flex-col border-r border-white/5 bg-[#101218] outline-none transition-colors cursor-pointer px-1.5 py-1.5 gap-1",
        selected
          ? "bg-[#16131F] ring-1 ring-inset ring-[#A78BFA]/55"
          : "hover:bg-[#131520]",
      )}
      aria-label={`Select track ${track.name}`}
      aria-pressed={selected}
    >
      {/* Identity */}
      <div className="flex-none flex items-baseline gap-1.5 min-w-0">
        <span
          className={cn(
            "flex-none text-[11px] font-black tracking-wide tabular-nums",
            selected ? "text-[#C4B5FD]" : "text-foreground/85",
          )}
        >
          {label}
        </span>
        <span className="flex-1 min-w-0 text-[8px] font-semibold text-foreground/75 truncate" title={track.name}>
          {track.name || "Audio"}
        </span>
        <span className="flex-none text-[6px] uppercase text-muted-foreground/45">
          {(track.format ?? "stereo").slice(0, 2).toUpperCase()}
        </span>
      </div>

      {/* Insert indicators + M/S */}
      <div className="flex-none flex items-center justify-between gap-1">
        <InsertDots chain={chain} />
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              dispatch(updateTrack(track.id, { muted: !track.muted }));
            }}
            title={track.muted ? "Unmute" : "Mute"}
            aria-pressed={!!track.muted}
            className={cn(
              "w-5 h-5 rounded-sm flex items-center justify-center transition-colors",
              track.muted
                ? "bg-amber-400/25 text-amber-400"
                : "text-muted-foreground/55 hover:text-foreground hover:bg-white/5",
            )}
          >
            {track.muted ? <VolumeX className="w-3.5 h-3.5" /> : <Volume2 className="w-3.5 h-3.5" />}
          </button>
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              dispatch(updateTrack(track.id, { solo: !track.solo }));
            }}
            title={track.solo ? "Unsolo" : "Solo"}
            aria-pressed={!!track.solo}
            className={cn(
              "w-5 h-5 rounded-sm text-[9px] font-black transition-colors",
              track.solo
                ? "bg-[#A78BFA]/30 text-[#C4B5FD]"
                : "text-muted-foreground/55 hover:text-[#C4B5FD] hover:bg-white/5",
            )}
          >
            S
          </button>
        </div>
      </div>

      {/* Pan rotary */}
      <div
        className="flex-none flex items-center justify-center"
        title={`Pan ${pan === 0 ? "center" : pan < 0 ? `L${-pan}` : `R${pan}`}`}
      >
        <ProfessionalRotaryControl
          label="PAN"
          value={pan}
          defaultValue={0}
          min={-100}
          max={100}
          step={1}
          size="compact"
          bipolar
          onChange={setPan}
          onGestureBegin={beginEffectDrag}
          onGestureEnd={() => endEffectDrag("Track pan")}
          formatValue={(v) =>
            Math.abs(v) < 1 ? "C" : v < 0 ? `L${Math.round(-v)}` : `R${Math.round(v)}`
          }
        />
      </div>

      {/* Meter pair + fader */}
      <div className="flex-1 min-h-0 flex items-stretch gap-1 px-0.5">
        <div className="flex-none w-[26px] flex items-stretch gap-[3px]">
          <MeterBar peakDb={tap?.leftPeakDb ?? null} rmsDb={tap?.leftRmsDb ?? null} />
          <MeterBar peakDb={tap?.rightPeakDb ?? null} rmsDb={tap?.rightRmsDb ?? null} />
        </div>
        <Slider
          orientation="vertical"
          min={-24}
          max={24}
          step={0.5}
          value={[gainDb]}
          aria-label={`${label} fader`}
          onPointerDown={() => beginEffectDrag()}
          onValueChange={([db]) => {
            tickEffectDrag();
            setGain(db);
          }}
          onValueCommit={() => endEffectDrag("Track fader")}
          onDoubleClick={() => setGain(0)}
          className="flex-1 min-w-0"
        />
      </div>

      {/* dB footer */}
      <div className="flex-none text-center text-[8px] font-mono text-foreground/85 tabular-nums leading-none">
        {gainDb >= 0 ? "+" : ""}
        {gainDb.toFixed(1)} dB
      </div>
    </div>
  );
}

function MasterStrip() {
  const dispatch = useEngineDispatch();
  const masterVolume = useEngineSelector((s) =>
    typeof s.masterVolume === "number" && Number.isFinite(s.masterVolume) ? s.masterVolume : 1,
  );
  const masterDb = 20 * Math.log10(Math.max(0.0001, masterVolume));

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

  const setDb = (db: number) => {
    const gain = Math.pow(10, db / 20);
    dispatch(setProjectMasterVolume(gain));
    void nativeAudioTransport.sessionSetVolume(gain).catch(() => {});
  };

  return (
    <div
      className="flex-none w-[128px] h-full flex flex-col items-stretch border-l border-[#A78BFA]/30 bg-[#131019] px-2 py-1.5 gap-1"
      role="region"
      aria-label="Master output"
    >
      <div className="flex-none flex items-baseline gap-1.5">
        <span className="text-[11px] font-black tracking-[0.14em] text-[#C4B5FD] tabular-nums">
          M1
        </span>
        <span className="text-[8px] font-bold uppercase tracking-[0.2em] text-[#A78BFA]/85">
          Master
        </span>
        <span className="flex-1" />
        <Sigma className="w-3.5 h-3.5 text-[#A78BFA]/70" aria-hidden />
      </div>
      <div className="flex-none text-[6px] uppercase tracking-[0.22em] text-muted-foreground/50">
        Stereo Out · Post-Fader
      </div>
      <div className="flex-none" aria-hidden />

      {/* Spacer keeps master visually aligned with strips' pan row */}
      <div className="flex-none h-[34px]" aria-hidden />

      {/* Meters + fader */}
      <div className="flex-1 min-h-0 flex items-stretch gap-1.5">
        <div className="flex-none w-[30px] flex items-stretch gap-[3px]">
          <MeterBar peakDb={meter?.leftPeakDb ?? null} rmsDb={meter?.leftRmsDb ?? null} />
          <MeterBar peakDb={meter?.rightPeakDb ?? null} rmsDb={meter?.rightRmsDb ?? null} />
        </div>
        <Slider
          orientation="vertical"
          min={-24}
          max={12}
          step={0.1}
          value={[Math.round(masterDb * 10) / 10]}
          aria-label="Master fader"
          onPointerDown={() => beginEffectDrag()}
          onValueChange={([db]) => {
            tickEffectDrag();
            setDb(db);
          }}
          onValueCommit={() => endEffectDrag("Master fader")}
          onDoubleClick={() => setDb(0)}
          className="flex-1 min-w-0"
        />
      </div>

      <div className="flex-none text-center text-[9px] font-mono text-[#C4B5FD] tabular-nums leading-none">
        {masterDb >= 0 ? "+" : ""}
        {masterDb.toFixed(1)} dB
      </div>
      <div className="flex-none text-center text-[6px] uppercase tracking-[0.22em] text-muted-foreground/45 leading-none">
        Output
      </div>
    </div>
  );
}

export function MixerStrips() {
  const audioTracks = useOrderedAudioTracks();
  const { trackId: resolvedId } = useWorkspaceTrack();

  return (
    <section
      className="h-full min-h-0 flex items-stretch bg-[#10111C] border border-[#292A3B] rounded-[10px] overflow-hidden select-none"
      role="region"
      aria-label="Mixer"
    >
      {audioTracks.length === 0 ? (
        <div className="flex-1 min-h-0 flex flex-col items-center justify-center gap-1 text-center">
          <p className="text-[10px] text-muted-foreground/60">No audio tracks</p>
          <p className="text-[8px] text-muted-foreground/45">Add an audio track to the timeline to mix.</p>
        </div>
      ) : (
        <>
          <div className="flex-1 min-w-0 flex items-stretch overflow-x-auto overflow-y-hidden custom-scrollbar">
            {audioTracks.map((t, i) => (
              <TrackStrip key={t.id} track={t} index={i} selected={resolvedId === t.id} />
            ))}
          </div>
          <MasterStrip />
        </>
      )}
    </section>
  );
}
