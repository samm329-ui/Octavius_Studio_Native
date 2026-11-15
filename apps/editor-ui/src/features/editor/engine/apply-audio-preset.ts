/**
 * apply-audio-preset.ts — one canonical preset-apply path for all scopes.
 *
 * Merging semantics match the rack's original contract: the preset's params
 * merge over the effect's current params and stamp `__preset: id` (one
 * dispatch; no auto-keyframing). Scope bindings:
 *   clip  → UPDATE_EFFECT full params + live param sync
 *   range → UPDATE_CLIP rangeEffects replacement + live reconcile (via setClipRangeEffects)
 *   track → SET_TRACK_EFFECTS full chain + track param sync
 */

import { getAudioPresets } from "../data/audio-presets";
import { updateEffectParams } from "./commands";
import {
  updateRangeEffectParams,
  type RangeEffectAttachment,
} from "./range-effects";
import { setTrackEffectParam, setTrackEffectParams } from "./audio-track-ops";
import type { Clip, EditorCommand } from "./engine-core";
import { syncAudioEffectParam } from "../bridge/audio-param-sync";

/** Structural minimum — accepts both data-layer and engine-layer effect
 *  shapes (their `params` index types differ; we only read/write them). */
type EffectLike = {
  id: string;
  kind: string;
  params?: Record<string, unknown>;
  enabled?: boolean;
};

export type PresetApplyScope =
  | { scope: "clip"; clip: Clip; effect: EffectLike }
  | { scope: "range"; clip: Clip; attachment: RangeEffectAttachment; effect: EffectLike }
  | { scope: "track"; trackId: string; effect: EffectLike };

function mergeParams(
  current: Record<string, unknown>,
  presetParams: Record<string, unknown>,
  presetId: string,
): Record<string, number | string | boolean> {
  const merged: Record<string, number | string | boolean> = {};
  const all: Record<string, unknown> = { ...current, ...presetParams, __preset: presetId };
  for (const [k, v] of Object.entries(all)) {
    if (typeof v === "number" || typeof v === "string" || typeof v === "boolean") merged[k] = v;
  }
  return merged;
}

export function applyPreset(
  dispatch: (cmd: EditorCommand) => void,
  target: PresetApplyScope,
  presetId: string,
): boolean {
  const presets = getAudioPresets(target.effect.kind);
  const preset = presets.find((p) => p.id === presetId);
  if (!preset?.params) return false;
  const current = (target.effect.params ?? {}) as Record<string, unknown>;
  const merged = mergeParams(current, preset.params, preset.id);

  if (target.scope === "track") {
    setTrackEffectParams(target.trackId, target.effect.id, merged);
    return true;
  }
  if (target.scope === "range") {
    updateRangeEffectParams((cmd) => dispatch(cmd), target.clip, target.attachment.id, merged);
    return true;
  }
  dispatch(updateEffectParams(target.clip.id, target.effect.id, merged));
  for (const [k, v] of Object.entries(merged)) {
    if (typeof v === "number") syncAudioEffectParam(target.clip.id, target.effect.id, k, v);
  }
  return true;
}

export function clearPreset(
  dispatch: (cmd: EditorCommand) => void,
  target: PresetApplyScope,
): boolean {
  const current = (target.effect.params ?? {}) as Record<string, unknown>;
  const merged: Record<string, number | string | boolean> = { __preset: "" };
  for (const [k, v] of Object.entries(current)) {
    if (typeof v === "number" || typeof v === "string" || typeof v === "boolean") merged[k] = v;
  }

  if (target.scope === "track") {
    setTrackEffectParam(target.trackId, target.effect.id, "__preset", "");
    return true;
  }
  if (target.scope === "range") {
    updateRangeEffectParams((cmd) => dispatch(cmd), target.clip, target.attachment.id, merged);
    return true;
  }
  dispatch(updateEffectParams(target.clip.id, target.effect.id, merged));
  return true;
}

export { getAudioPresets };
