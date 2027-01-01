/**
 * useKeyframeStore - Module-level shared state
 * Uses a module-level ref so ALL components share the same keyframe data.
 * Syncs to the engine store via dispatch on every mutation.
 *
 * Canonical property identity (see engine/property-registry.ts):
 *  - Built-in clip properties use legacy ids ("opacity", "positionX", ...).
 *  - Effect parameters use "effect.{effectInstanceId}.{paramPath}" paths and
 *    are resolved through the property registry derived from EffectControl
 *    schemas â€” the store never hard-codes individual effects.
 *
 * Store-of-truth policy (spec Phase 9):
 *  - This module remains the hot read path for playback (no React).
 *  - The engine store's Project.keyframesByClip stays the persistence layer.
 *  - A one-way subscription re-hydrates this singleton whenever the engine
 *    state changes EXTERNALLY (project load, undo/redo) â€” closing the
 *    historical dual-store desync.
 */

import { useCallback, useMemo, useSyncExternalStore } from "react";
import {
  KeyframeTrack,
  Keyframe,
  InterpolationType,
  KeyValue,
  sampleKeyframeTrack,
  copyKeyframes as copyKfs,
  snapKeyframeTime,
  type CopiedKeyframe,
  type EasingPresetRef,
} from "../engine/keyframe-engine";
import { engineStore } from "../engine";
import { removeKeyframeTrack, removeKeyframeTracks, clearKeyframesForClip } from "../engine/commands";
import { createGestureBatch } from "../bridge/native-gesture-batch";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import { syncAudioClipKeyframes } from "../bridge/audio-param-sync";
import {
  BUILTIN_PROPERTIES,
  resolvePropertyDefinition,
  resolveEffectParamDef,
  resolveMaskParamDef,
  parseEffectPropertyId,
  isEffectPropertyId,
  makeEffectPropertyId,
  type PropertyDefinition,
} from "../engine/property-registry";
import { getEffectDef } from "../data/video-effects";

export type { KeyframeTrack, Keyframe, InterpolationType, KeyValue, EasingPresetRef };
export { sampleKeyframeTrack };

/**
 * Legacy union of built-in animatable properties. Kept for backward
 * compatibility; new effect-param tracks use arbitrary "effect.*" paths.
 */
export type AnimatableProperty =
  | "opacity"
  | "positionX"
  | "positionY"
  | "scale"
  | "scaleX"
  | "scaleY"
  | "rotation"
  | "anchorX"
  | "anchorY"
  | "volume"
  | "blur"
  | "brightness"
  | "contrast"
  | "saturation"
  | "cropLeft"
  | "cropRight"
  | "cropTop"
  | "cropBottom"
  | "timeRemap"
  | "frameBlend";

/** Any canonical property path (built-in name or "effect.*" path). */
export type PropertyId = string;

// â”€â”€â”€ Built-in property tables (derived from the registry â€” single source) â”€â”€â”€â”€

export const PROPERTY_DEFAULTS: Record<PropertyId, number> = Object.fromEntries(
  BUILTIN_PROPERTIES.map((d) => [d.id, d.defaultValue as number])
) as Record<PropertyId, number>;

export const PROPERTY_RANGES: Record<PropertyId, [number, number]> = Object.fromEntries(
  BUILTIN_PROPERTIES.map((d) => [d.id, [d.min ?? 0, d.max ?? 100] as [number, number]])
) as Record<PropertyId, [number, number]>;

export const PROPERTY_LABELS: Record<PropertyId, string> = Object.fromEntries(
  BUILTIN_PROPERTIES.map((d) => [d.id, d.label])
) as Record<PropertyId, string>;

export function isBuiltInProperty(id: PropertyId): id is AnimatableProperty {
  return id in PROPERTY_DEFAULTS;
}

/** Registry-driven default for any property path (effect params included). */
export function getDefaultValue(property: PropertyId): number {
  if (isBuiltInProperty(property)) return PROPERTY_DEFAULTS[property];
  const def = resolvePropertyDefinition(property);
  const v = def.defaultValue;
  return typeof v === "number" ? v : Number(v) || 0;
}

type ClipKeyframes = Record<PropertyId, KeyframeTrack>;

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Module-level shared state (singleton â€” all components see the same data)
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

let _keyframesByClip: Record<string, ClipKeyframes> = {};
let _listeners: Set<() => void> = new Set();
/** Bumped on EVERY data mutation â€” lets non-React consumers (RAF driver)
 *  detect edits cheaply without diffing tracks. */
let _version = 0;

/** Tracks the engine-state keyframes reference produced by OUR OWN pushes so
 * the hydration subscriber can tell internal syncs from external changes.
 * Only the LAST pushed/adopted reference is skipped: a WeakSet of every map
 * ever touched also swallowed maps restored by undo, leaving the store
 * showing the undone state (D3). Older maps must be re-adopted when the
 * engine returns to them; a redundant re-adoption is safe (engine truth). */
let _ours: object | null = null;

/** Mark a keyframes reference as "produced by this module (or by the hydrate
 * path adopting engine truth verbatim); never re-hydrate from it". */
function markOurs(ref: unknown): void {
  if (ref && typeof ref === "object") {
    _ours = ref as object;
  }
}

function emitChange() {
  _version++;
  for (const listener of _listeners) {
    listener();
  }
}

/** Monotonic counter of keyframe-data mutations (for imperative consumers). */
export function getKeyframesVersion(): number {
  return _version;
}

function subscribe(listener: () => void): () => void {
  _listeners.add(listener);
  return () => _listeners.delete(listener);
}

function getSnapshot(): Record<string, ClipKeyframes> {
  return _keyframesByClip;
}

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Hydration â€” Phase 9 Stage B/C/D
 * Re-adopts engine state after project load / undo / redo. Runs once per
 * module load; identity checks make it a no-op during normal editing.
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

export function hydrateFromProject(keyframesByClip: Record<string, ClipKeyframes> | undefined): void {
  const next = keyframesByClip ?? {};
  _keyframesByClip = next;
  markOurs(next);
  emitChange();
}

let clipboardProjectId = engineStore.getState().id;

// Subscribe once. Every engine mutation flows through here; the two identity
// checks make normal playback/editing free while undo/load stay correct.
engineStore.subscribe(
  (state) => {
    if (state.id !== clipboardProjectId) {
      clipboardProjectId = state.id;
      _clipboard = null;
    }
    const engineKf = (state as { keyframesByClip?: Record<string, ClipKeyframes> }).keyframesByClip;
    if (!engineKf) return;
    if (_ours !== null && engineKf === _ours) return;
    hydrateFromProject(engineKf);
  },
  { skipPlayhead: true }
);

/** Read keyframes directly from module-level state (no React subscription). Used by playback. */
export function getKeyframesDirect(): Record<string, ClipKeyframes> {
  return _keyframesByClip;
}

/** Sample a value directly from module-level state. Used by playback. */
export function sampleValueDirect(
  clipId: string,
  property: PropertyId,
  timeMs: number
): number {
  const track = _keyframesByClip[clipId]?.[property];
  if (!track || track.keyframes.length === 0) return getDefaultValue(property);
  return sampleKeyframeTrack(track, timeMs);
}

// Edit commands are executed by Rust. The subscription above adopts the
// resulting native projection; empty tracks remain temporary panel state.
function editKeyframe(clipId: string, property: PropertyId, keyframeId: string | undefined,
  patch: Record<string, unknown>, timeMs?: number): void {
  void dispatchEditorCommand({
    type: "EDIT_KEYFRAME",
    payload: { clipId, property, keyframeId, timeMs, patch, defaultValue: keyframeId ? undefined : getDefaultValue(property) },
  });
}

const keyframeGestureBatch = createGestureBatch();

export function beginKeyframeEdit(): void {
  keyframeGestureBatch.begin();
}

export function endKeyframeEdit(description?: string): void {
  keyframeGestureBatch.end(description);
}

/** Restore the snapshot captured before a cancelled keyframe gesture. */
export function cancelKeyframeEdit(before: ReturnType<typeof engineStore.captureForBatch>): void {
  keyframeGestureBatch.cancel(before);
}

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Keyframe clipboard (spec Â§28)
 * Copy sets are stored per source property; pasting is allowed across
 * compatible value domains only (numberâ†”number, colorâ†”color, discreteâ†”same).
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

let _clipboard: { property: PropertyId; keyframes: CopiedKeyframe[] } | null = null;

export function getKeyframeClipboard(): { property: PropertyId; keyframes: CopiedKeyframe[] } | null {
  return _clipboard;
}

function domainsCompatible(a: PropertyId, b: PropertyId): boolean {
  const da = resolvePropertyDefinition(a).valueType;
  const db = resolvePropertyDefinition(b).valueType;
  if (da === db) return true;
  // numbers may paste onto numeric-ish unknown tracks and vice versa
  return da === "number" || db === "number";
}

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Animated Property Discovery (spec â€” Dynamic Keyframe Panel Â§2)
 * The panel is DATA-DRIVEN: groups are derived from the actual keyframe
 * tracks + the property registry. No per-effect conditionals, ever.
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

export type PropertyGroup = "motion" | "crop" | "audio" | "adjustments" | "effects" | "masks" | "other";

export interface DiscoveredProperty {
  /** Canonical property path. */
  path: string;
  label: string;
  group: PropertyGroup;
  track: KeyframeTrack;
  def: PropertyDefinition;
  /** Present for effect params. */
  effectId?: string;
  effectKind?: string;
  effectName?: string;
  /** Present for mask params. */
  maskId?: string;
  maskName?: string;
}

function builtinGroup(id: string): PropertyGroup {
  if (id.startsWith("crop")) return "crop";
  if (id === "volume") return "audio";
  if (id === "blur" || id === "brightness" || id === "contrast" || id === "saturation") return "adjustments";
  return "motion";
}

/**
 * All ANIMATED properties on a clip (â‰¥1 keyframe), grouped for the panel.
 * Effect display names resolve through the clip's appliedEffects; unknown
 * params fall back to registry defaults so hand-authored data still shows.
 */
export function getAnimatedPropertiesForClip(clipId: string): DiscoveredProperty[] {
  const clipKFs = getKeyframesDirect()[clipId];
  if (!clipKFs) return [];

  let effectsById: Map<string, { kind: string } > | null = null;
  let masksById: Map<string, { name: string } > | null = null;
  try {
    const state = engineStore.getState() as {
      clips?: Record<string, { appliedEffects?: { id: string; kind: string }[]; details?: { masks?: { masks?: { id: string; name: string }[] } } }>;
      tracks?: Record<string, { appliedEffects?: { id: string; kind: string }[] }>;
    };
    // Track-chain owners (`track:{id}`) keep their AppliedEffects on the
    // track, not on a clip — resolve effect metadata from there so track
    // lanes render with identical names/defs.
    const ownerEffects = clipId.startsWith("track:")
      ? state.tracks?.[clipId.slice("track:".length)]?.appliedEffects
      : state.clips?.[clipId]?.appliedEffects;
    if (ownerEffects) {
      effectsById = new Map(ownerEffects.map((e) => [e.id, e]));
    }
    const maskList = state.clips?.[clipId]?.details?.masks?.masks;
    if (maskList) {
      masksById = new Map(maskList.map((m) => [m.id, m]));
    }
  } catch {
    effectsById = null;
    masksById = null;
  }

  const out: DiscoveredProperty[] = [];
  for (const [path, track] of Object.entries(clipKFs)) {
    if (!track || track.keyframes.length === 0) continue;

    if (path.startsWith("mask.")) {
      const parts = path.split(".");
      if (parts.length >= 3) {
        const maskId = parts[1];
        const channel = parts.slice(2).join(".");
        const maskObj = masksById?.get(maskId);
        const maskName = maskObj?.name ?? `Mask ${maskId.slice(0, 4)}`;
        const def = resolveMaskParamDef(maskId, channel);
        out.push({
          path,
          label: `${maskName} â€¢ ${def.label}`,
          group: "masks",
          track,
          def,
          maskId,
          maskName,
        });
        continue;
      }
    }

    if (isBuiltInProperty(path)) {
      out.push({
        path,
        label: PROPERTY_LABELS[path],
        group: builtinGroup(path),
        track,
        def: resolvePropertyDefinition(path),
      });
      continue;
    }

    if (isEffectPropertyId(path)) {
      const parsed = parseEffectPropertyId(path)!;
      const eff = effectsById?.get(parsed.effectId);
      const kind = eff?.kind ?? "";
      const controls = (kind && getEffectDef(kind)?.controls) || undefined;
      const def = resolveEffectParamDef(parsed.effectId, controls, parsed.paramKey);
      out.push({
        path,
        label: def.label,
        group: "effects",
        track,
        def,
        effectId: parsed.effectId,
        effectKind: kind || undefined,
        effectName: (kind && getEffectDef(kind)?.name) || undefined,
      });
      continue;
    }

    // Unknown legacy/hand-authored track â€” still visible, never hidden.
    const def = resolvePropertyDefinition(path);
    out.push({ path, label: def.label, group: "other", track, def });
  }
  return out;
}

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Public hook
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

/**
 * Delete every keyframe track belonging to an applied effect (or ALL applied
 * effects when effectId is omitted). Called when an effect is removed from
 * the Effect Controls panel so its keyframe lanes don't linger orphaned.
 */
export function removeEffectParamTracks(clipId: string, effectId?: string): void {
  const clipKFs = _keyframesByClip[clipId];
  if (!clipKFs) return;
  const prefix = effectId ? `effect.${effectId}.` : "effect.";
  const doomed = Object.keys(clipKFs).filter((p) => p.startsWith(prefix));
  if (doomed.length === 0) return;
  const rest = { ...clipKFs };
  for (const p of doomed) delete rest[p];
  _keyframesByClip = { ..._keyframesByClip, [clipId]: rest };
  emitChange();
  // One atomic command for the whole effect: N tracks must cost ONE undo entry.
  void dispatchEditorCommand(removeKeyframeTracks(clipId, doomed));
  const s = engineStore.getState() as { keyframesByClip?: Record<string, ClipKeyframes> };
  markOurs(s.keyframesByClip);
  syncAudioClipKeyframes(clipId, (s.keyframesByClip?.[clipId] ?? {}) as Record<string, unknown>);
}

/**
 * Mark a property as animated in the singleton.
 *
 * An empty track is UI state only: persisting it would put a keyframeless
 * track into the project and VCS (K5). The first keyframe syncs the track.
 */
export function enableKeyframeProperty(clipId: string, property: PropertyId): void {
  const clipKFs = _keyframesByClip[clipId] ?? {};
  if (clipKFs[property]) return;
  _keyframesByClip = {
    ..._keyframesByClip,
    [clipId]: {
      ...clipKFs,
      [property]: {
        property,
        keyframes: [],
        defaultValue: getDefaultValue(property),
      },
    },
  };
  emitChange();
}

export function useKeyframeStore() {
  // All components share the same _keyframesByClip via useSyncExternalStore
  const keyframesByClip = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);

  const addKeyframe = useCallback((
    clipId: string, property: PropertyId, timeMs: number, value: KeyValue,
    interpolation: InterpolationType = "linear",
  ) => {
    editKeyframe(clipId, property, undefined, { value, interpolation }, timeMs);
  }, []);

  const removeKeyframe = useCallback((clipId: string, property: PropertyId, keyframeId: string) => {
    void dispatchEditorCommand({ type: "KEYFRAME_REMOVE", payload: { clipId, property, keyframeId } });
  }, []);

  const moveKeyframe = useCallback((
    clipId: string, property: PropertyId, keyframeId: string, newTimeMs: number,
  ) => {
    editKeyframe(clipId, property, keyframeId, {}, newTimeMs);
  }, []);

  const updateKeyframeValue = useCallback((
    clipId: string, property: PropertyId, keyframeId: string, value: KeyValue,
  ) => {
    editKeyframe(clipId, property, keyframeId, { value });
  }, []);

  const updateInterpolation = useCallback((
    clipId: string, property: PropertyId, keyframeId: string, interpolation: InterpolationType,
  ) => {
    editKeyframe(clipId, property, keyframeId, { interpolation });
  }, []);

  const updateHandle = useCallback((
    clipId: string, property: PropertyId, keyframeId: string, side: "in" | "out", dx: number, dy: number,
  ) => {
    editKeyframe(clipId, property, keyframeId, side === "in" ? { inHandle: [dx, dy] } : { outHandle: [dx, dy] });
  }, []);

  const updatePreset = useCallback((
    clipId: string, property: PropertyId, keyframeId: string, preset: EasingPresetRef | null,
  ) => {
    editKeyframe(clipId, property, keyframeId, { presetRef: preset });
  }, []);

  const getValue = useCallback((
    clipId: string,
    property: PropertyId,
    timeMs: number
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return getDefaultValue(property);
    const track = clipKFs[property];
    if (!track) return getDefaultValue(property);
    return sampleKeyframeTrack(track, timeMs);
  }, []);

  const hasKeyframes = useCallback((
    clipId: string,
    property: PropertyId
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return false;
    const track = clipKFs[property];
    return !!(track && track.keyframes.length > 0);
  }, []);

  const getClipKeyframes = useCallback((clipId: string) => {
    return _keyframesByClip[clipId] ?? {};
  }, []);

  const getTrack = useCallback((clipId: string, property: PropertyId) => {
    return _keyframesByClip[clipId]?.[property];
  }, []);

  const enableProperty = useCallback((clipId: string, property: PropertyId) => {
    enableKeyframeProperty(clipId, property);
  }, []);

  /**
   * Disable animation for a property.
   *
   * Lifecycle rule (spec requirement #3, documented policy):
   * disabling animation removes the tracks entirely; the clip's static
   * property values are NOT modified â€” whatever static value the property
   * had before animation keeps applying. (Premiere-equivalent: removing all
   * keyframes stops animation; the parameter falls back to its static value.)
   */
  const disableProperty = useCallback((clipId: string, property: PropertyId) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const { [property]: _, ...rest } = clipKFs;
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: rest,
    };
    emitChange();
    // An empty track was never persisted (K5), so only remove a track that
    // actually exists natively. Otherwise the command would be a declined
    // no-op reported as divergence.
    const persisted = (
      engineStore.getState() as unknown as {
        keyframesByClip?: Record<string, Record<string, unknown>>;
      }
    ).keyframesByClip?.[clipId]?.[property];
    if (persisted) {
      // Facade-routed: the whole-track removal crosses into the native store
      // with the same command, so no separate native mirror is needed.
      void dispatchEditorCommand(removeKeyframeTrack(clipId, property));
      const s = engineStore.getState() as { keyframesByClip?: Record<string, ClipKeyframes> };
      markOurs(s.keyframesByClip);
    }
  }, []);

  /** Delete ALL keyframe data for a clip (used when clips are removed/split-cleanup). */
  const removeClip = useCallback((clipId: string) => {
    const { [clipId]: _, ...rest } = _keyframesByClip;
    _keyframesByClip = rest;
    emitChange();
    // Facade-routed: the whole-clip clear crosses into the native store with
    // the same command, so no separate native mirror is needed.
    void dispatchEditorCommand(clearKeyframesForClip(clipId));
    const s = engineStore.getState() as { keyframesByClip?: Record<string, ClipKeyframes> };
    markOurs(s.keyframesByClip);
  }, []);

  /**
   * Copy keyframes (by id, or the whole track when ids omitted) to the
   * clipboard. Relative timing/values/interpolation/handles preserved.
   */
  const copyKeyframes = useCallback((clipId: string, property: PropertyId, keyframeIds?: string[]) => {
    const track = _keyframesByClip[clipId]?.[property];
    if (!track) return false;
    const ids = keyframeIds ?? track.keyframes.map((k) => k.id);
    const copied = copyKfs(track, ids);
    if (!copied) return false;
    _clipboard = { property, keyframes: copied };
    return true;
  }, []);

  /**
   * Paste the clipboard into `property` at `atTimeMs` (clip-local).
   * Rejects incompatible value domains (e.g. color â†’ number). Returns the
   * number of pasted keyframes (0 when rejected/empty clipboard).
   */
  const pasteKeyframes = useCallback((
    clipId: string,
    property: PropertyId,
    atTimeMs: number
  ): number => {
    if (!_clipboard || _clipboard.keyframes.length === 0) return 0;
    if (!domainsCompatible(_clipboard.property, property)) return 0;
    // Clipboard times are already relative to the first copied key. Native
    // code assigns IDs, resolves collisions and applies the offset atomically.
    const source: KeyframeTrack = {
      property: _clipboard.property, defaultValue: getDefaultValue(property),
      keyframes: _clipboard.keyframes.map((key, index) => ({
        id: String(index), time: key.relTime, value: key.value, interpolation: key.interpolation,
        handles: key.handles, incomingInterpolation: key.incomingInterpolation,
        outgoingInterpolation: key.outgoingInterpolation, inHandle: key.inHandle,
        outHandle: key.outHandle, presetRef: key.presetRef,
      })),
    };
    void dispatchEditorCommand({ type: "PASTE_KEYFRAME_TRACK", payload: { clipId, property, source, offsetMs: atTimeMs } });
    return _clipboard.keyframes.length;
  }, []);

  /**
   * Snap a time against sibling keyframes (cross-property, same clip) and
   * the frame grid. Pure lookup â€” UI drag handlers call this before moving.
   */
  const snapTime = useCallback((
    clipId: string,
    property: PropertyId,
    timeMs: number,
    opts: { fps?: number; excludeIds?: string[]; toleranceMs?: number } = {}
  ): number => {
    const clipKFs = _keyframesByClip[clipId];
    const candidates: number[] = [];
    if (clipKFs) {
      for (const [prop, kt] of Object.entries(clipKFs)) {
        if (!kt) continue;
        const sameTrack = prop === property;
        for (const k of kt.keyframes) {
          // Never snap a keyframe to itself or its drag siblings.
          if (sameTrack && opts.excludeIds?.includes(k.id)) continue;
          candidates.push(k.time);
        }
      }
    }
    return snapKeyframeTime(timeMs, { fps: opts.fps, candidates, toleranceMs: opts.toleranceMs });
  }, []);

  return useMemo(() => ({
    keyframesByClip,
    addKeyframe,
    removeKeyframe,
    moveKeyframe,
    updateKeyframeValue,
    updateInterpolation,
    updateHandle,
    updatePreset,
    copyKeyframes,
    pasteKeyframes,
    snapTime,
    getValue,
    hasKeyframes,
    getClipKeyframes,
    getTrack,
    enableProperty,
    disableProperty,
    removeClip,
  }), [
    keyframesByClip,
    addKeyframe,
    removeKeyframe,
    moveKeyframe,
    updateKeyframeValue,
    updateInterpolation,
    updateHandle,
    copyKeyframes,
    pasteKeyframes,
    snapTime,
    updatePreset,
    getValue,
    hasKeyframes,
    getClipKeyframes,
    getTrack,
    enableProperty,
    disableProperty,
    removeClip,
  ]);
}

/** Convenience: canonical path for an applied-effect param. Re-exported here so panels share one import. */
export { makeEffectPropertyId };

export default useKeyframeStore;
