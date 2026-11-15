"use client";

/**
 * inspector-effect-tab.tsx — Effect tab of the inspector.
 * Full rotary parameter surface for the selected chain effect (clip FX,
 * range FX or track FX), reusing the expanded editor + registry + keyframe
 * system. The detail binds the SAME instance the rack and console bind —
 * one canonical parameter identity, no shadow state.
 *
 * Keyframe owner: clip/range effects are clip-local under the clip id;
 * track effects are absolute timeline ms under `track:{trackId}`.
 */

import React from "react";
import { Trash2 } from "lucide-react";
import type { AppliedEffect } from "../../data/video-effects";
import {
  getAudioEffectDef,
  getAvailableChainableAudioEffects,
} from "../../data/audio-effects";
import { getAudioPresets } from "../../data/audio-presets";
import { toggleEffect } from "../../engine/commands";
import {
  removeRangeEffect,
  toggleRangeEffect,
  updateRangeEffectParams,
  getClipRangeEffects,
} from "../../engine/range-effects";
import { syncAudioEffectParam } from "../../bridge/audio-param-sync";
import {
  setTrackEffectParam,
  toggleTrackEffect,
} from "../../engine/audio-track-ops";
import {
  applyPreset,
  clearPreset,
  type PresetApplyScope,
} from "../../engine/apply-audio-preset";
import { AudioEffectExpandedEditor } from "../components/audio-fx/audio-effect-expanded-editor";
import { PresetField } from "../components/audio-fx/primitives";
import type { Clip, EditorCommand } from "../../engine/engine-core";

export type InspectorEffectTarget =
  | { kind: "clip"; effect: AppliedEffect }
  | { kind: "range"; effect: ReturnType<typeof getClipRangeEffects>[number] }
  | { kind: "track"; effect: AppliedEffect; trackId: string };

const fmtSecs = (ms: number) => `${(ms / 1000).toFixed(3)}s`;

export function EffectInspector({
  clip,
  target,
  dispatch,
  onRemove,
}: {
  /** May be null — track-scope effects need no clip context. */
  clip: Clip | null;
  target: InspectorEffectTarget;
  dispatch: (cmd: EditorCommand) => void;
  onRemove: () => void;
}) {
  const available = getAvailableChainableAudioEffects();
  const def = getAudioEffectDef(target.effect.kind);
  if (!def) {
    return <p className="p-3 text-[10px] text-muted-foreground">Effect definition unavailable.</p>;
  }

  const isRange = target.kind === "range";
  const isTrack = target.kind === "track";
  const trackTarget = isTrack ? target : null;
  const trackId = trackTarget?.trackId ?? null;
  const rangeEffect = isRange ? target.effect : null;
  const clipEffect = !isRange && !isTrack ? target.effect : null;
  const params = (target.effect.params ?? {}) as Record<string, number | string | boolean>;

  // Keyframe owner: clip/range effects are clip-local; track effects are
  // absolute timeline ms under the track owner.
  const ownerId = trackId ? `track:${trackId}` : clip?.id ?? "";

  const onParamChange = (key: string, value: number | string | boolean) => {
    if (isTrack && trackId) {
      setTrackEffectParam(trackId, target.effect.id, key, value);
      return;
    }
    if (isRange && rangeEffect && clip) {
      updateRangeEffectParams((cmd) => dispatch(cmd), clip, rangeEffect.id, {
        ...rangeEffect.params,
        [key]: value,
      });
      return;
    }
    if (clipEffect && clip) {
      const next = { ...(clipEffect.params ?? {}), [key]: value };
      dispatch({ type: "UPDATE_EFFECT", payload: { clipId: clip.id, effectId: clipEffect.id, params: next } });
      if (typeof value === "number") syncAudioEffectParam(clip.id, clipEffect.id, key, value);
    }
  };

  const onReset = (key: string) => {
    const ctrl = def.controls.find((c) => c.key === key);
    if (!ctrl) return;
    onParamChange(key, ctrl.default as number | string | boolean);
  };

  const enabled =
    isRange || isTrack
      ? target.effect.enabled !== false
      : clipEffect!.enabled !== false;

  const pseudoEffect: AppliedEffect = {
    id: target.effect.id,
    kind: target.effect.kind,
    params,
    enabled,
  };

  const toggleEnabled = () => {
    if (isTrack && trackId) {
      toggleTrackEffect(trackId, target.effect.id, !enabled);
      return;
    }
    if (isRange && rangeEffect && clip) {
      toggleRangeEffect((cmd) => dispatch(cmd), clip, rangeEffect.id);
      return;
    }
    if (clipEffect && clip) {
      dispatch(toggleEffect(clip.id, clipEffect.id, clipEffect.enabled === false));
    }
  };

  // Shared preset path (engine/apply-audio-preset) — one binding for all scopes.
  const presetScope: PresetApplyScope | null = isTrack && trackId
    ? { scope: "track", trackId, effect: pseudoEffect }
    : isRange && rangeEffect && clip
      ? { scope: "range", clip, attachment: rangeEffect, effect: pseudoEffect }
      : clipEffect && clip
        ? { scope: "clip", clip, effect: pseudoEffect }
        : null;
  const presets = getAudioPresets(def.kind);
  const appliedPresetId =
    typeof params.__preset === "string" ? (params.__preset as string) : "";
  const appliedPreset = presets.find((p) => p.id === appliedPresetId);

  const scopeLine = isTrack
    ? "TRACK FX · post-mix insert · every clip on the track"
    : isRange && rangeEffect
      ? `RANGE FX · ${fmtSecs(rangeEffect.startMs)}–${fmtSecs(rangeEffect.endMs)}`
      : "CLIP FX · whole clip";

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-2 pb-1 border-b border-white/5">
        <div className="min-w-0">
          <button
            type="button"
            onClick={toggleEnabled}
            title="Bypass / enable"
            className="text-[12px] font-semibold text-foreground hover:text-[#C4B5FD] truncate text-left"
          >
            {def.name}
          </button>
          <div className="text-[8px] text-[#A78BFA]/80 font-mono uppercase tracking-wider">
            {scopeLine}
          </div>
        </div>
        <div className="flex items-center gap-1 flex-none">
          <label className="flex items-center gap-1 text-[8px] text-muted-foreground cursor-pointer select-none">
            <input type="checkbox" className="accent-[#A78BFA]" checked={enabled} onChange={toggleEnabled} />
            On
          </label>
          <button
            onClick={onRemove}
            title="Remove effect"
            className="p-1 rounded text-muted-foreground/50 hover:text-red-400 hover:bg-white/5"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {presets.length > 0 && presetScope && (
        <PresetField
          presets={presets}
          appliedId={appliedPresetId}
          appliedName={appliedPreset?.name}
          disabled={!enabled}
          onApply={(presetId) => applyPreset(dispatch, presetScope, presetId)}
          onClear={() => clearPreset(dispatch, presetScope)}
        />
      )}

      <AudioEffectExpandedEditor
        effect={pseudoEffect}
        def={def}
        clipId={ownerId}
        disabled={!enabled}
        onParamChange={onParamChange}
        onReset={onReset}
      />
      {!available.some((d) => d.kind === def.kind) && (
        <p className="text-[7.5px] text-muted-foreground/50 px-1">
          This effect is retained for existing projects but is hidden from the new-effects library.
        </p>
      )}
    </div>
  );
}
