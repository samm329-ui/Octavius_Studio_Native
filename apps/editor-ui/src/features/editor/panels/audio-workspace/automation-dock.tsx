"use client";

/**
 * automation-dock.tsx — Automation tab of the processing dock.
 *
 * Two scopes, one keyframe engine:
 *   Clip  — lanes under the clip's owner in keyframesByClip, clip-local ms.
 *           (Range-effect lanes ride along, effect.{rangeId}.{param}.)
 *   Track — lanes under `track:{trackId}` for the console's track,
 *           absolute timeline ms. Track-chain params only.
 *
 * Parameter lanes are backed by the real keyframe engine (use-keyframe-store):
 * adding a lane seeds a keyframe at the playhead; the rack/console rotary
 * controls show the evaluated value; export parity comes from the same
 * tracks (native collects them per owner at render time).
 *
 * Read + keyframe editing is the supported workflow. Write / Touch / Latch
 * are surfaced but disabled — progressive automation is a follow-up, and
 * this build does not pretend to record.
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import {
  useEngineSelector,
  useEnginePlayhead,
} from "../../engine";
import { engineStore } from "../../engine/engine-core";
import { selectActiveClip, selectSelection, selectAllClips, selectDuration } from "../../engine/selectors";
import {
  useKeyframeStore,
  getAnimatedPropertiesForClip,
} from "../../store/use-keyframe-store";
import { getAudioEffectDef } from "../../data/audio-effects";
import { getClipRangeEffects } from "../../engine/range-effects";
import { resolveWorkspaceTrack, trackOwnerKey } from "../../engine/audio-track-ops";
import type { AppliedEffect } from "../../data/video-effects";
import { Plus, Diamond } from "lucide-react";
import {
  AutomationLaneList,
  LaneSearchPopup,
} from "./automation-lane-list";
import { AutomationLaneEditor } from "./automation-lane-editor";
import {
  useAudioEditor,
  useAudioEditorApplyScope,
  useAudioEditorSelectedTrackId,
} from "./audio-editor-store";

const LANE_COLORS = ["#A855F7", "#38BDF8", "#C084FC", "#818CF8", "#F472B6", "#34D399", "#FBBF24"] as const;

interface LaneCandidate {
  property: string;
  label: string;
  group: "clip" | "effect";
}

export function AutomationDock() {
  const playhead = useEnginePlayhead();
  const kfStore = useKeyframeStore();
  const { store: audioStore } = useAudioEditor();
  const applyScope = useAudioEditorApplyScope();
  const selectedTrackId = useAudioEditorSelectedTrackId();
  const trackScope = applyScope === "track";

  const rawActiveClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);
  const state = useEngineSelector((s) => s);
  const durationMs = Math.max(1000, useEngineSelector(selectDuration));

  const clip =
    rawActiveClip ??
    (selection.length > 0 ? allClips.find((c) => c.id === selection[0]) : undefined) ??
    allClips.find((c) => c.type === "audio" || (c.details as any)?.hasAudio) ??
    null;

  const clipId = clip?.id ?? null;
  const clipFrom = clip?.display?.from ?? 0;
  const clipTo = clip?.display?.to ?? 1000;
  const playheadLocal = Math.max(0, Math.min(clipTo - clipFrom, playhead - clipFrom));

  const track = trackScope
    ? resolveWorkspaceTrack(state, {
        trackId: selectedTrackId,
        clipTrackId: clip?.trackId ?? null,
      })
    : null;

  // Owner + time domain for the active scope. Track lanes live at absolute
  // timeline ms (origin = 0); clip lanes stay clip-local.
  const ownerId = trackScope ? (track ? trackOwnerKey(track.id) : null) : clipId;
  const laneFrom = trackScope ? 0 : clipFrom;
  const laneTo = trackScope ? durationMs : clipTo;
  const ownerPlayhead = trackScope
    ? Math.max(0, Math.min(durationMs, playhead))
    : playheadLocal;

  const animated = ownerId ? getAnimatedPropertiesForClip(ownerId) : [];
  // Range-effect tracks (clip scope only) are addressed as
  // effect.{rfId}.{param}; resolve their display names so lanes don't read
  // as bare parameter names.
  const rangeEffectNames = useMemo(
    () =>
      trackScope
        ? new Map<string, string>()
        : new Map(
            getClipRangeEffects(clip).map((r) => [
              r.id,
              getAudioEffectDef(r.kind)?.name ?? r.kind,
            ]),
          ),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [clip, kfStore.keyframesByClip, trackScope],
  );
  const lanes = useMemo(
    () =>
      animated
        .filter((p) => p.group === "audio" || p.group === "effects")
        .map((p, i) => {
          const effectId = p.path.startsWith("effect.") ? p.path.split(".")[1] : undefined;
          const rangeName = effectId ? rangeEffectNames.get(effectId) : undefined;
          return {
            id: p.path,
            property: p.path,
            label: p.effectName
              ? `${p.effectName} • ${p.label}`
              : rangeName
                ? `${rangeName} (range) • ${p.label}`
                : p.label,
            count: p.track.keyframes.length,
            color: LANE_COLORS[i % LANE_COLORS.length],
          };
        }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [animated, kfStore.keyframesByClip, rangeEffectNames],
  );

  const [selectedLaneId, setSelectedLaneId] = useState<string | null>(null);
  const [lanePickerOpen, setLanePickerOpen] = useState(false);
  const [laneQuery, setLaneQuery] = useState("");
  const lanePickerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!lanePickerOpen) return;
    const onDown = (e: PointerEvent) => {
      if (!lanePickerRef.current?.contains(e.target as Node)) {
        setLanePickerOpen(false);
      }
    };
    window.addEventListener("pointerdown", onDown, true);
    return () => window.removeEventListener("pointerdown", onDown, true);
  }, [lanePickerOpen]);

  const effectiveSelected =
    selectedLaneId && lanes.some((l) => l.id === selectedLaneId)
      ? selectedLaneId
      : lanes[0]?.id ?? null;

  const candidates = useMemo((): LaneCandidate[] => {
    if (trackScope) {
      if (!track) return [];
      const out: LaneCandidate[] = [];
      const existing = new Set(lanes.map((l) => l.property));
      const pushFrom = (effects: AppliedEffect[]) => {
        for (const eff of effects) {
          const def = getAudioEffectDef(eff.kind);
          if (!def) continue;
          for (const ctrl of def.controls) {
            if (ctrl.type !== "range" || ctrl.animatable === false) continue;
            const property = `effect.${eff.id}.${ctrl.key}`;
            if (existing.has(property)) continue;
            out.push({ property, label: `${def.name} • ${ctrl.label}`, group: "effect" });
          }
        }
      };
      pushFrom((track.appliedEffects ?? []) as AppliedEffect[]);
      const q = laneQuery.trim().toLowerCase();
      return q ? out.filter((c) => c.label.toLowerCase().includes(q)) : out;
    }
    if (!clip) return [];
    const out: LaneCandidate[] = [];
    const existing = new Set(lanes.map((l) => l.property));
    if (!existing.has("volume")) {
      out.push({ property: "volume", label: "Volume", group: "clip" });
    }
    const pushFrom = (effects: AppliedEffect[]) => {
      for (const eff of effects) {
        const def = getAudioEffectDef(eff.kind);
        if (!def) continue;
        for (const ctrl of def.controls) {
          if (ctrl.type !== "range" || ctrl.animatable === false) continue;
          const property = `effect.${eff.id}.${ctrl.key}`;
          if (existing.has(property)) continue;
          out.push({ property, label: `${def.name} • ${ctrl.label}`, group: "effect" });
        }
      }
    };
    const applied = (clip.appliedEffects ?? clip.details?.appliedEffects ?? []) as AppliedEffect[];
    pushFrom(applied);
    const rangeEffects = getClipRangeEffects(clip).map((r) => ({
      id: r.id,
      kind: r.kind,
      params: r.params,
      enabled: r.enabled,
    })) as AppliedEffect[];
    pushFrom(rangeEffects);
    const q = laneQuery.trim().toLowerCase();
    return q ? out.filter((c) => c.label.toLowerCase().includes(q)) : out;
  }, [trackScope, track, clip, lanes, laneQuery]);

  const addLane = useCallback(
    (property: string) => {
      if (!ownerId) return;
      const state = engineStore.getState() as any;
      let value = 0;
      if (property === "volume") {
        value = 100;
      } else {
        const parts = property.split(".");
        const effectId = parts[1];
        const paramKey = parts.slice(2).join(".");
        const eff = trackScope
          ? (((state?.tracks?.[track?.id ?? ""]?.appliedEffects ?? []) as AppliedEffect[]).find(
              (e) => e.id === effectId,
            ))
          : (() => {
              const appliedNow = (state?.clips?.[ownerId]?.appliedEffects ??
                state?.clips?.[ownerId]?.details?.appliedEffects ??
                []) as AppliedEffect[];
              const rangeNow = getClipRangeEffects(state?.clips?.[ownerId]);
              return appliedNow.find((e) => e.id === effectId) ??
                (rangeNow.find((e) => e.id === effectId) as AppliedEffect | undefined);
            })();
        const raw = eff?.params?.[paramKey];
        value = typeof raw === "number" ? raw : Number(raw ?? 0) || 0;
      }
      // ownerPlayhead is already in the keyframe domain for both scopes
      // (clip-local for clips, absolute timeline for tracks).
      kfStore.addKeyframe(
        ownerId,
        property as never,
        Math.max(0, Math.min(laneTo - laneFrom, ownerPlayhead)),
        value,
        "linear",
      );
      setSelectedLaneId(property);
      setLanePickerOpen(false);
    },
    [ownerId, kfStore, laneFrom, laneTo, ownerPlayhead, trackScope, track?.id],
  );
  const removeLane = useCallback(
    (property: string) => {
      if (!ownerId) return;
      kfStore.disableProperty(ownerId, property as never);
      setSelectedLaneId(null);
    },
    [ownerId, kfStore],
  );

  const addPointAtPlayhead = useCallback(
    (property: string) => {
      if (!ownerId) return;
      const value = kfStore.getValue(ownerId, property as never, ownerPlayhead);
      // ownerPlayhead is already in the keyframe domain for both scopes
      // (clip-local for clips, absolute timeline for tracks).
      kfStore.addKeyframe(
        ownerId,
        property as never,
        Math.max(0, Math.min(laneTo - laneFrom, ownerPlayhead)),
        value,
        "linear",
      );
    },
    [ownerId, kfStore, laneFrom, laneTo, ownerPlayhead],
  );

  const setLaneInterpolation = useCallback(
    (property: string, interpolation: "linear" | "bezier" | "hold") => {
      if (!ownerId) return;
      const laneTrack = kfStore.getTrack(ownerId, property as never);
      if (!laneTrack) return;
      for (const keyframe of laneTrack.keyframes) {
        kfStore.updateInterpolation(ownerId, property as never, keyframe.id, interpolation);
      }
    },
    [ownerId, kfStore],
  );

  const laneAtPlayheadValue = useCallback(
    (property: string): number => {
      if (!ownerId) return 0;
      const v = kfStore.getValue(ownerId, property as never, ownerPlayhead);
      return typeof v === "number" ? v : Number(v) || 0;
    },
    [ownerId, kfStore, ownerPlayhead],
  );

  if (trackScope && !track) {
    return (
      <div className="h-full flex items-center justify-center text-[10px] text-muted-foreground select-none">
        No audio track — add one to automate the track chain.
      </div>
    );
  }

  if (!trackScope && !clipId) {
    return (
      <div className="h-full flex items-center justify-center text-[10px] text-muted-foreground select-none">
        Select an audio clip to edit its automation lanes.
      </div>
    );
  }

  const activeLane = lanes.find((l) => l.id === effectiveSelected) ?? null;
  const scopeButton = (id: "clip" | "track", label: string) => (
    <button
      key={id}
      type="button"
      onClick={() => audioStore.setApplyScope(id)}
      aria-pressed={(applyScope === "track") === (id === "track")}
      title={id === "track" ? "Automate the selected track's insert chain (absolute timeline)" : "Automate the selected clip (clip-local time)"}
      className={cn(
        "px-1.5 py-0.5 text-[8px] font-semibold uppercase tracking-wider transition-colors",
        (applyScope === "track") === (id === "track")
          ? "bg-[#A78BFA]/20 text-[#A78BFA]"
          : "text-muted-foreground/45 hover:text-foreground",
      )}
    >
      {label}
    </button>
  );

  return (
    <div className="h-full flex flex-col min-h-0 text-[10px] select-none">
      {/* Header */}
      <div className="h-7 flex-none flex items-center justify-between px-2 border-b border-border/30 bg-[#0E1015] gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-[9px] font-bold uppercase tracking-[0.16em] text-[#A78BFA]">Automation</span>
          <div className="flex items-center rounded border border-white/10 overflow-hidden">
            {scopeButton("clip", "Clip")}
            {scopeButton("track", "Track")}
          </div>
          <span className="text-[8px] text-muted-foreground/60 font-mono truncate">
            {trackScope ? track?.name : clip?.name || "clip"} · {lanes.length} lane{lanes.length === 1 ? "" : "s"}
          </span>
        </div>
        <div className="flex items-center gap-1.5 flex-none">
          {/* Modes — progressive. Read is the shipping workflow. */}
          <div className="flex items-center rounded border border-white/10 overflow-hidden" title="Write / Touch / Latch are progressive automation — Read + keyframe editing is the shipping workflow in this build">
            {(["read", "write", "touch", "latch"] as const).map((mode) => (
              <span
                key={mode}
                className={cn(
                  "px-1.5 py-0.5 text-[8px] font-semibold uppercase tracking-wider",
                  mode === "read"
                    ? "bg-[#A78BFA]/20 text-[#A78BFA]"
                    : "text-muted-foreground/35 cursor-not-allowed",
                )}
              >
                {mode}
              </span>
            ))}
          </div>
          <div className="relative" ref={lanePickerRef}>
            <button
              type="button"
              onClick={() => setLanePickerOpen((v) => !v)}
              className="flex items-center gap-1 px-1.5 py-0.5 rounded border border-[#A78BFA]/30 text-[8.5px] font-semibold text-[#A78BFA] hover:bg-[#A78BFA]/15"
            >
              <Plus className="w-2.5 h-2.5" /> Lane
            </button>
            {lanePickerOpen && (
              <LaneSearchPopup
                query={laneQuery}
                onQueryChange={setLaneQuery}
                candidates={candidates}
                onPick={addLane}
              />
            )}
          </div>
        </div>
      </div>

      {/* Body */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <AutomationLaneList
          lanes={lanes.map((lane) => ({ ...lane, value: laneAtPlayheadValue(lane.property) }))}
          selectedLaneId={effectiveSelected}
          onSelect={setSelectedLaneId}
          onRemove={removeLane}
        />
        {/* Lane editor */}
        <div className="flex-1 min-w-0 overflow-y-auto bg-[#08090C]">
          {activeLane && ownerId ? (
            <AutomationLaneEditor
              clipId={ownerId}
              laneLabel={activeLane.label}
              property={activeLane.property}
              clipFrom={laneFrom}
              clipTo={laneTo}
              playheadLocal={ownerPlayhead}
              kfStore={kfStore}
              onAddPoint={() => addPointAtPlayhead(activeLane.property)}
              onSetInterpolation={(interp) => setLaneInterpolation(activeLane.property, interp)}
            />          ) : (
            <div className="h-full flex flex-col items-center justify-center gap-1.5 text-center p-3">
              <Diamond className="w-5 h-5 text-[#A78BFA]/40" />
              <p className="text-[10px] font-medium text-foreground">No lane selected</p>
              <p className="text-[9px] text-muted-foreground max-w-[300px]">
                Add a lane with + Lane. The rack's ◇ stopwatch on any parameter creates one too.
                {trackScope && " Track lanes keyframe the track chain at absolute timeline positions."}
              </p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
