/**
 * audio-track-ops.ts — operations over the TRACK-scope insert chain.
 *
 * The track chain is an ordered list of AppliedEffect on `track.appliedEffects`.
 * Native DSP order == UI order (the rack renders it verbatim). Every mutation
 * replaces the whole array via SET_TRACK_EFFECTS in one beginBatch/endBatch —
 * one undo entry per gesture. The native session applies the chain post-mix
 * per track in both live playback and export; clip effects, range effects and
 * the track chain compose in that order and never share state.
 *
 * Automation for track-chain parameters uses the SAME keyframe engine as clip
 * effects; lanes live under the owner `track:{trackId}` in keyframesByClip
 * with property paths `effect.{effectId}.{param}` (nothing new to learn).
 */

import {
  engineStore,
  type AppliedEffect,
  type Project,
  type Track,
} from "./engine-core";
import { nanoid } from "./engine-core/types";
import { setTrackEffects } from "./commands";
import {
  getAudioEffectDef,
  type AudioEffectDef,
} from "../data/audio-effects";
import { removeEffectParamTracks } from "../store/use-keyframe-store";
import { syncTrackEffectParam } from "../bridge/audio-param-sync";

export const TRACK_OWNER_PREFIX = "track:";
export const trackOwnerKey = (trackId: string): string =>
  `${TRACK_OWNER_PREFIX}${trackId}`;

export function defaultParamsForDef(def: AudioEffectDef | undefined): Record<string, string | number | boolean> {
  const out: Record<string, string | number | boolean> = {};
  if (!def) return out;
  for (const ctrl of def.controls) {
    if (
      ctrl.default !== undefined &&
      (typeof ctrl.default === "number" ||
        typeof ctrl.default === "string" ||
        typeof ctrl.default === "boolean")
    ) {
      out[ctrl.key] = ctrl.default;
    }
  }
  return out;
}

export function getTrackChain(state: Project, trackId: string): AppliedEffect[] {
  return (state.tracks[trackId]?.appliedEffects ?? []) as AppliedEffect[];
}

/**
 * Read the numeric value of `key` on the FIRST slot of `kind` in a track
 * chain — the raw stored value, whether or not the slot is bypassed
 * (callers decide how to present bypass). Returns null when the slot does
 * not exist or the value is non-numeric.
 */
export function getTrackSlotParam(
  chain: AppliedEffect[],
  kind: string,
  key: string,
): number | null {
  const slot = chain.find((e) => e.kind === kind);
  if (!slot) return null;
  const v = Number((slot.params as Record<string, unknown> | undefined)?.[key]);
  return Number.isFinite(v) ? v : null;
}

/**
 * Resolve the track the workspace operates on.
 * Priority: explicit workspace selection (audio-editor-store) → active clip's
 * track (callers pass it) → first audio track in the sequence.
 */
export function resolveWorkspaceTrack(
  state: Project,
  selection: { trackId?: string | null; clipTrackId?: string | null },
): Track | null {
  const seq = state.sequences[state.rootSequenceId];
  if (selection.trackId && state.tracks[selection.trackId]) {
    return state.tracks[selection.trackId];
  }
  if (selection.clipTrackId && state.tracks[selection.clipTrackId]) {
    return state.tracks[selection.clipTrackId];
  }
  const firstAudio = (seq?.trackIds ?? [])
    .map((id) => state.tracks[id])
    .find((t) => t && (t.type === "audio" || t.group === "audio"));
  return firstAudio ?? null;
}

function setChain(trackId: string, effects: AppliedEffect[], label: string): void {
  engineStore.beginBatch();
  try {
    engineStore.dispatch(setTrackEffects(trackId, effects));
  } finally {
    engineStore.endBatch(label);
  }
}

/** Insert a NEW instance of `kind` at the end of the track chain. */
export function addTrackEffect(
  trackId: string,
  kind: string,
  params?: Record<string, string | number | boolean>,
): AppliedEffect {
  const state = engineStore.getState();
  const def = getAudioEffectDef(kind);
  const effect: AppliedEffect = {
    id: nanoid(),
    kind,
    params: { ...defaultParamsForDef(def), ...(params ?? {}) },
    enabled: true,
  };
  setChain(trackId, [...getTrackChain(state, trackId), effect], `Add ${def?.name ?? kind}`);
  return effect;
}

/**
 * Core Console slot semantics: find the existing instance of `kind` on this
 * track, or create one (enabled, registry defaults) if absent. One instance
 * per kind per slot — the Core Console never silently grows duplicates.
 */
export function ensureTrackSlot(trackId: string, kind: string): { effect: AppliedEffect; created: boolean } {
  const state = engineStore.getState();
  const existing = getTrackChain(state, trackId).find((e) => e.kind === kind);
  if (existing) return { effect: existing, created: false };
  return { effect: addTrackEffect(trackId, kind), created: true };
}

export function toggleTrackEffect(trackId: string, effectId: string, enabled: boolean): void {
  const state = engineStore.getState();
  setChain(
    trackId,
    getTrackChain(state, trackId).map((e) =>
      e.id === effectId ? { ...e, enabled } : e,
    ),
    enabled ? "Enable track effect" : "Bypass track effect",
  );
}

export function removeTrackEffect(trackId: string, effectId: string): void {
  const state = engineStore.getState();
  setChain(
    trackId,
    getTrackChain(state, trackId).filter((e) => e.id !== effectId),
    "Remove track effect",
  );
  try {
    removeEffectParamTracks(trackOwnerKey(trackId), effectId);
  } catch {
    /* keyframe cleanup is best-effort */
  }
}

export function reorderTrackEffect(trackId: string, effectId: string, dir: -1 | 1): void {
  const state = engineStore.getState();
  const chain = getTrackChain(state, trackId);
  const idx = chain.findIndex((e) => e.id === effectId);
  const to = idx + dir;
  if (idx < 0 || to < 0 || to >= chain.length) return;
  const next = [...chain];
  const [item] = next.splice(idx, 1);
  next.splice(to, 0, item);
  setChain(trackId, next, "Reorder track effects");
}

/** Move a track-chain effect to an absolute index (drag-and-drop reorder). */
export function moveTrackEffectTo(trackId: string, effectId: string, targetIndex: number): void {
  const state = engineStore.getState();
  const chain = getTrackChain(state, trackId);
  const idx = chain.findIndex((e) => e.id === effectId);
  if (idx < 0) return;
  const to = Math.max(0, Math.min(chain.length - 1, Math.round(targetIndex)));
  if (to === idx) return;
  const next = [...chain];
  const [item] = next.splice(idx, 1);
  next.splice(to, 0, item);
  setChain(trackId, next, "Reorder track effects");
}

/**
 * Write a single parameter on a track-chain effect. Dispatches the whole
 * replacement array (one batch = one undo entry per gesture) AND nudges the
 * native session so Continuous params slew live through the mailbox.
 */
export function setTrackEffectParam(
  trackId: string,
  effectId: string,
  key: string,
  value: number | string | boolean,
): void {
  const state = engineStore.getState();
  const chain = getTrackChain(state, trackId);
  const next = chain.map((e) =>
    e.id === effectId ? { ...e, params: { ...(e.params ?? {}), [key]: value } } : e,
  );
  setChain(trackId, next, "Edit track effect");
  if (typeof value === "number") syncTrackEffectParam(trackId, effectId, key, value);
}

/** Write many params at once (e.g. preset apply on a track-chain effect). */
export function setTrackEffectParams(
  trackId: string,
  effectId: string,
  params: Record<string, string | number | boolean>,
): void {
  const state = engineStore.getState();
  const chain = getTrackChain(state, trackId);
  const next = chain.map((e) =>
    e.id === effectId ? { ...e, params: { ...(e.params ?? {}), ...params } } : e,
  );
  setChain(trackId, next, "Apply track effect params");
  for (const [k, v] of Object.entries(params)) {
    if (typeof v === "number") syncTrackEffectParam(trackId, effectId, k, v);
  }
}

export function resetTrackEffectParams(trackId: string, effectId: string, def: AudioEffectDef | undefined): void {
  setTrackEffectParams(trackId, effectId, defaultParamsForDef(def));
}
