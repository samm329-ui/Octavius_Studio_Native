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
 *   MASTER — directly after the last channel strip, separated by a clear
 *   divider: persisted project.masterVolume fader + post-master mix meters.
 *
 * Channel strips are a fixed 84px; Master is 96px; neither stretches. The
 * mixer region in the bottom band is sized to content (capped, scrolling)
 * by the workspace — never a stretched channel across dead space.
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
      className="relative flex-1 min-w-0 h-full rounded-[3px] bg-[#1B1E28] overflow-hidden"
      role="meter"
      aria-valuemin={-60}
      aria-valuemax={0}
      aria-valuenow={Number.isFinite(peakDb ?? NaN) ? Math.round(peakDb as number) : -60}
    >
      {/* RMS body */}
      <div
        className={cn(
          "absolute bottom-0 left-0 right-0 rounded-[3px] transition-[height] duration-75",
          hot ? "bg-[#F06C72]" : warm ? "bg-[#E9B45B]" : "bg-[#55D6A0]",
        )}
        style={{ height: `${Math.max(0, Math.min(100, rms * 100))}%` }}
      />
      {/* Peak tick */}
      {peak > 0.004 && (
        <div
          className={cn(
            "absolute left-0 right-0 h-[2px]",
            hot ? "bg-[#F06C72]" : "bg-[#E7E8EF]/55",
          )}
          style={{ bottom: `calc(${Math.min(100, peak * 100)}% - 1px)` }}
        />
      )}
    </div>
  );
}

/** Reference scale for fader meters: 0 / −6 / −12 / −24 dBFS + floor. */
function FaderScale() {
  const marks: Array<{ db: number; label: string }> = [
    { db: 0, label: "0" },
    { db: -6, label: "−6" },
    { db: -12, label: "−12" },
    { db: -24, label: "−24" },
    { db: -60, label: "−∞" },
  ];
  return (
    <div className="relative w-4 flex-none h-full select-none" aria-hidden>
      {marks.map(({ db, label }) => {
        const top = (1 - meterDbToUnit(db)) * 100;
        return (
          <span
            key={db}
            className="absolute right-0 text-[8px] font-mono text-[#5C606E] leading-none"
            style={{ top: `${top}%`, transform: "translateY(-50%)", fontVariantNumeric: "tabular-nums" }}
          >
            {label}
          </span>
        );
      })}
    </div>
  );
}

function InsertDots({ chain }: { chain: NonNullable<Track["appliedEffects"]> }) {
  if (chain.length === 0) {
    return (
      <span className="text-[8px] text-[#5C606E] leading-none">No inserts</span>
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
            "flex-none w-1.5 h-1.5 rounded-full border",
            e.enabled === false
              ? "border-[#383C4A] bg-transparent"
              : "border-[#A78BFA]/70 bg-[#A78BFA]/80",
          )}
        />
      ))}
      {chain.length > 10 && (
        <span className="text-[8px] font-mono text-[#5C606E]">+{chain.length - 10}</span>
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
        "relative flex-none w-[94px] h-full flex flex-col border-r border-[#20222D] outline-none transition-colors duration-150 cursor-pointer px-2 py-2 gap-1.5",
        selected
          ? "bg-[#1A1B26]"
          : "bg-transparent hover:bg-white/[0.02]",
      )}
      aria-label={`Select track ${track.name}`}
      aria-pressed={selected}
    >
      {/* Selected — 2px accent edge, not a glow */}
      {selected && (
        <span aria-hidden className="absolute left-0 top-0 bottom-0 w-[2px] bg-[#A78BFA]" />
      )}
      {/* Identity */}
      <div className="flex-none flex items-baseline gap-1.5 min-w-0">
        <span
          className={cn(
            "flex-none text-[12px] font-semibold tabular-nums",
            selected ? "text-[#C4B5FD]" : "text-[#E7E8EF]",
          )}
        >
          {label}
        </span>
        <span className="flex-1 min-w-0 text-[10px] font-medium text-[#A9ACB9] truncate" title={track.name}>
          {track.name || "Audio"}
        </span>
        <span className="flex-none text-[8px] font-mono text-[#5C606E]">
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
              "w-6 h-6 rounded-md flex items-center justify-center transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60",
              track.muted
                ? "bg-[rgba(233,180,91,0.18)] text-[#E9B45B]"
                : "text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04]",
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
              "w-6 h-6 rounded-md text-[10px] font-semibold transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60",
              track.solo
                ? "bg-[rgba(167,139,250,0.2)] text-[#C4B5FD]"
                : "text-[#858A99] hover:text-[#C4B5FD] hover:bg-white/[0.04]",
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
          label="Pan"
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

      {/* Meter pair + scale + fader */}
      <div className="flex-1 min-h-0 flex items-stretch gap-1 px-0.5">
        <div className="flex-none w-[24px] flex items-stretch gap-[3px]">
          <MeterBar peakDb={tap?.leftPeakDb ?? null} rmsDb={tap?.leftRmsDb ?? null} />
          <MeterBar peakDb={tap?.rightPeakDb ?? null} rmsDb={tap?.rightRmsDb ?? null} />
        </div>
        <FaderScale />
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
          className="flex-1 min-w-0 daw-fader"
        />
      </div>

      {/* dB footer */}
      <div className="flex-none text-center text-[10px] font-mono text-[#E7E8EF] leading-none" style={{ fontVariantNumeric: "tabular-nums" }}>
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
      className="flex-none w-[104px] h-full flex flex-col items-stretch bg-[#181922] px-2 py-2 gap-1.5"
      role="region"
      aria-label="Master output"
    >
      <div className="flex-none flex items-baseline gap-1.5">
        <span className="text-[12px] font-semibold text-[#E7E8EF] tabular-nums">Master</span>
        <span className="flex-1" />
        <Sigma className="w-3.5 h-3.5 text-[#858A99]" aria-hidden />
      </div>
      <div className="flex-none text-[8px] font-medium text-[#858A99]">
        Stereo out · post-fader
      </div>
      <div className="flex-none" aria-hidden />

      {/* Spacer keeps master visually aligned with strips' pan row */}
      <div className="flex-none h-[34px]" aria-hidden />

      {/* Meters + scale + fader */}
      <div className="flex-1 min-h-0 flex items-stretch gap-1 px-0.5">
        <div className="flex-none w-[26px] flex items-stretch gap-[3px]">
          <MeterBar peakDb={meter?.leftPeakDb ?? null} rmsDb={meter?.leftRmsDb ?? null} />
          <MeterBar peakDb={meter?.rightPeakDb ?? null} rmsDb={meter?.rightRmsDb ?? null} />
        </div>
        <FaderScale />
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
          className="flex-1 min-w-0 daw-fader"
        />
      </div>

      <div className="flex-none text-center text-[10px] font-mono text-[#E7E8EF] leading-none" style={{ fontVariantNumeric: "tabular-nums" }}>
        {masterDb >= 0 ? "+" : ""}
        {masterDb.toFixed(1)} dB
      </div>
      <div className="flex-none text-center text-[8px] font-medium text-[#858A99] leading-none">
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
      className="h-full min-h-0 flex items-stretch bg-[#151720] border border-[#1F212C] rounded-lg overflow-hidden select-none"
      role="region"
      aria-label="Mixer"
    >
      {audioTracks.length === 0 ? (
        <div className="flex-1 min-h-0 flex flex-col items-center justify-center gap-1 text-center">
          <p className="text-[10px] text-[#A9ACB9]">No audio tracks</p>
          <p className="text-[9px] text-[#858A99]">Add an audio track to the timeline to mix.</p>
        </div>
      ) : (
        <div className="flex-1 min-w-0 flex items-stretch overflow-x-auto overflow-y-hidden custom-scrollbar">
          {audioTracks.map((t, i) => (
            <TrackStrip key={t.id} track={t} index={i} selected={resolvedId === t.id} />
          ))}
          {/* Clear separator before Master */}
          <div
            className="flex-none w-px self-stretch my-2 mx-1.5 bg-[#20222D]"
            aria-hidden
          />
          <MasterStrip />
          <div className="flex-none w-1 h-full" aria-hidden />
        </div>
      )}
    </section>
  );
}
