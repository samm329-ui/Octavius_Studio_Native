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
  addKeyframe as addKf,
  removeKeyframe as removeKf,
  moveKeyframe as moveKf,
  updateKeyframeValue as updateKfValue,
  updateKeyframeInterpolation as updateKfInterp,
  updateKeyframeHandle as updateKfHandle,
  sampleKeyframeTrack,
  copyKeyframes as copyKfs,
  pasteKeyframes as pasteKfs,
  snapKeyframeTime,
  updateKeyframePreset as updateKfPreset,
  type CopiedKeyframe,
  type EasingPresetRef,
} from "../engine/keyframe-engine";
import { engineStore } from "../engine";
import { setKeyframeTrack, removeKeyframeTrack, removeKeyframeTracks, clearKeyframesForClip } from "../engine/commands";
import { nativeContentRouter } from "../bridge/native-content-driver";
import { createGestureBatch } from "../bridge/native-gesture-batch";
import { isNativeShell } from "../bridge/native-event-bridge";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import { isNativeAuthority } from "../bridge/native-authority";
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
  // A project swap invalidates any half-finished paste; carrying a clipboard
  // from a previous project would insert foreign keyframes by stale atTimeMs.
  _clipboard = null;
  emitChange();
}

// Subscribe once. Every engine mutation flows through here; the two identity
// checks make normal playback/editing free while undo/load stay correct.
engineStore.subscribe(
  (state) => {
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

function getOrCreateTrack(
  clipKeyframes: ClipKeyframes,
  property: PropertyId
): KeyframeTrack {
  return (
    clipKeyframes[property] ?? {
      property,
      keyframes: [],
      defaultValue: getDefaultValue(property),
    }
  );
}

/** Report a native mirror failure without breaking the local edit (Lock 7). */
function reportMirrorError(where: string) {
  return (error: unknown) => {
    console.error(`[keyframe-store] native ${where} mirror failed`, error);
  };
}

/** Read one key back from an updated track (per-key native legs need it). */
function trackKey(track: KeyframeTrack | undefined, id: string) {
  return track?.keyframes.find((k) => k.id === id);
}

/**
 * EA-05 recovery for a failed per-key native leg: put the pre-op track back
 * — but ONLY when the singleton still holds exactly the track this op
 * installed. The identity check is the rapid-edit guard: a newer op on the
 * same track replaces the object, so a late failure from an older op can
 * never overwrite a newer (possibly successful) edit. If the newer op also
 * failed, its own recovery restores this op's `applied` track first, and
 * this op's check then passes and restores its own `previous` — the chain
 * unwinds in order. Runs at most once per failed op: promise settlement
 * handlers are mutually exclusive.
 */
function rollbackKeyframeTrack(
  clipId: string,
  property: PropertyId,
  restore: { previous: KeyframeTrack; applied: KeyframeTrack } | undefined,
): void {
  if (!restore) return;
  if (_keyframesByClip[clipId]?.[property] !== restore.applied) return;
  _keyframesByClip = {
    ..._keyframesByClip,
    [clipId]: { ..._keyframesByClip[clipId], [property]: restore.previous },
  };
  emitChange();
  syncToEngine(clipId, property, true);
}

/**
 * Mirror one per-key edit natively (plan V2 Phase 5). The local leg already
 * ran via syncToEngine; this is the fire-and-forget native leg over the
 * matching octavius_keyframe_* endpoint. Whole-track ops (handles, presets,
 * enable/disable, clip removal) have no per-key native counterpart and ride
 * SET_KEYFRAME_TRACK-family commands through the dispatch facade instead.
 *
 * EA-05: every outcome is handled. `true` keeps the optimistic edit;
 * `false` (declined) and in-shell `null` (not sent) roll the track back via
 * `restore`; a rejection reports and rolls back the same way. Off-shell
 * `null` is the web build's local-only contract and is ignored.
 */
function mirrorKeyframeOp(
  leg: "add" | "remove" | "move" | "update",
  clipId: string,
  property: PropertyId,
  key?: { id: string; time: number; value: KeyValue; interpolation: InterpolationType },
  restore?: { previous: KeyframeTrack; applied: KeyframeTrack },
) {
  const base = { clipId, property: property as string };
  const pending = (() => {
    switch (leg) {
      case "add":
        if (!key) return null;
        return nativeContentRouter.keyframeAdd({
          ...base,
          timeMs: key.time,
          value: key.value,
          interpolation: key.interpolation,
          keyframeId: key.id,
        });
      case "remove":
        if (!key) return null;
        return nativeContentRouter.keyframeRemove({ ...base, keyframeId: key.id });
      case "move":
        if (!key) return null;
        return nativeContentRouter.keyframeMove({ ...base, keyframeId: key.id, timeMs: key.time });
      case "update":
        if (!key) return null;
        return nativeContentRouter.keyframeUpdate({
          ...base,
          keyframeId: key.id,
          value: key.value,
          interpolation: key.interpolation,
        });
    }
  })();
  if (!pending) return;
  void pending.then(
    (result) => {
      if (result === true) return;
      if (result === null && !isNativeShell()) return; // web local-only
      reportMirrorError(`keyframe-${leg}`)(
        new Error(
          `native keyframe-${leg} ${result === false ? "declined" : "did not apply"} (${clipId}.${property})`,
        ),
      );
      rollbackKeyframeTrack(clipId, property, restore);
    },
    (error: unknown) => {
      reportMirrorError(`keyframe-${leg}`)(error);
      rollbackKeyframeTrack(clipId, property, restore);
    },
  );
}

/** Dispatch the updated track to the engine store (immediate, no closure issues) */
function syncToEngine(clipId: string, property: PropertyId, localOnly = false) {
  const track = _keyframesByClip[clipId]?.[property];
  if (track) {
    const command = setKeyframeTrack(clipId, property, track);
    if (localOnly) {
      // Per-key edits already mirror natively through the per-key endpoints.
      // Crossing the whole track too would write the native store twice and
      // cost two undo entries for one edit (K1). Local leg only; under native
      // authority it is the same non-undoable optimistic preview the facade
      // would apply.
      engineStore.dispatch(command, { skipHistory: isNativeAuthority() });
    } else {
      // Facade-routed: the local leg applies synchronously and the SAME
      // command crosses into the native store, so the native keyframe
      // track can never lag behind the editor's.
      void dispatchEditorCommand(command);
    }
    // Capture AFTER dispatch: the reducer produces a new keyframesByClip
    // object; marking THAT as our last-pushed reference is what tells the
    // hydration subscriber "this external-looking change was ours".
    const s = engineStore.getState() as { keyframesByClip?: Record<string, ClipKeyframes> };
    markOurs(s.keyframesByClip);

    if (property === "volume" || property.startsWith("effect.")) {
      syncAudioClipKeyframes(clipId, (s.keyframesByClip?.[clipId] ?? {}) as Record<string, unknown>);
    }
  }
}

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Undo batching â€” spec Â§27
 * A drag should produce ONE history entry:
 *   beginKeyframeEdit() â†’ transient updates â†’ endKeyframeEdit("reason")
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

// D10: the gesture must be ONE undo entry on BOTH stacks. The local batch
// alone left the native store recording every pointer move as its own Rust
// history entry (measured: 10 moves = 10 undo units unbatched, 1 batched),
// so begin/end now also open/close the native transaction. A dedicated
// instance keeps keyframe edits from closing another gesture's batch.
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
    clipId: string,
    property: PropertyId,
    timeMs: number,
    value: KeyValue,
    interpolation: InterpolationType = "linear"
  ) => {
    const clipKFs = _keyframesByClip[clipId] ?? {};
    const track = getOrCreateTrack(clipKFs, property);
    const updated = addKf(track, { time: timeMs, value, interpolation });
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property, true);
    // Per-key native leg (same-time replace: read the winning key back).
    const created = updated.keyframes.find((k) => k.time === timeMs);
    if (created) {
      mirrorKeyframeOp("add", clipId, property, {
        id: created.id,
        time: created.time,
        value: created.value,
        interpolation: created.interpolation,
      }, { previous: track, applied: updated });
    }
  }, []);

  const removeKeyframe = useCallback((
    clipId: string,
    property: PropertyId,
    keyframeId: string
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const track = clipKFs[property];
    if (!track) return;
    const updated = removeKf(track, keyframeId);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property, true);
    mirrorKeyframeOp("remove", clipId, property, {
      id: keyframeId,
      time: 0,
      value: 0,
      interpolation: "linear",
    }, { previous: track, applied: updated });
  }, []);

  const moveKeyframe = useCallback((
    clipId: string,
    property: PropertyId,
    keyframeId: string,
    newTimeMs: number
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const track = clipKFs[property];
    if (!track) return;
    const updated = moveKf(track, keyframeId, newTimeMs);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property, true);
    const moved = trackKey(updated, keyframeId);
    if (moved) {
      mirrorKeyframeOp("move", clipId, property, {
        id: moved.id,
        time: moved.time,
        value: moved.value,
        interpolation: moved.interpolation,
      }, { previous: track, applied: updated });
    }
  }, []);

  const updateKeyframeValue = useCallback((
    clipId: string,
    property: PropertyId,
    keyframeId: string,
    value: KeyValue
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const track = clipKFs[property];
    if (!track) return;
    const updated = updateKfValue(track, keyframeId, value);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property, true);
    const edited = trackKey(updated, keyframeId);
    if (edited) {
      mirrorKeyframeOp("update", clipId, property, {
        id: edited.id,
        time: edited.time,
        value: edited.value,
        interpolation: edited.interpolation,
      }, { previous: track, applied: updated });
    }
  }, []);

  const updateInterpolation = useCallback((
    clipId: string,
    property: PropertyId,
    keyframeId: string,
    interpolation: InterpolationType
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const track = clipKFs[property];
    if (!track) return;
    const updated = updateKfInterp(track, keyframeId, interpolation);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property, true);
    const edited = trackKey(updated, keyframeId);
    if (edited) {
      mirrorKeyframeOp("update", clipId, property, {
        id: edited.id,
        time: edited.time,
        value: edited.value,
        interpolation: edited.interpolation,
      }, { previous: track, applied: updated });
    }
  }, []);

  /**
   * Drag one bezier handle of a keyframe (graph editor). The whole drag is
   * wrapped by the caller in beginKeyframeEdit/endKeyframeEdit so it becomes
   * ONE undo entry.
   */
  const updateHandle = useCallback((
    clipId: string,
    property: PropertyId,
    keyframeId: string,
    side: "in" | "out",
    dx: number,
    dy: number
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const track = clipKFs[property];
    if (!track) return;
    const updated = updateKfHandle(track, keyframeId, side, dx, dy);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property);
  }, []);

  const updatePreset = useCallback((
    clipId: string,
    property: PropertyId,
    keyframeId: string,
    preset: EasingPresetRef | null,
  ) => {
    const clipKFs = _keyframesByClip[clipId];
    if (!clipKFs) return;
    const track = clipKFs[property];
    if (!track) return;
    const updated = updateKfPreset(track, keyframeId, preset);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property);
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
    const clipKFs = _keyframesByClip[clipId] ?? {};
    const track = getOrCreateTrack(clipKFs, property);
    const updated = pasteKfs(track, _clipboard.keyframes, atTimeMs);
    _keyframesByClip = {
      ..._keyframesByClip,
      [clipId]: { ...clipKFs, [property]: updated },
    };
    emitChange();
    syncToEngine(clipId, property);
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
