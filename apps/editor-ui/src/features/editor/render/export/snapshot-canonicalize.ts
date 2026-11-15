/**
 * render/export/snapshot-canonicalize.ts — Canonicalization boundary
 *
 * Pure functions that convert EDITOR state into the canonical snapshot
 * representation (the render contract shared with the native runtime).
 *
 * Per the architectural principles in NATIVE_EXPORT_PARITY_PLAN.md:
 *   - One canonical representation per property.
 *   - Legacy fields are migrated HERE, at the writer boundary, and never
 *     flow into the snapshot.
 *   - Runtime rendering (browser export + Rust) consumes ONLY the canonical
 *     representation.
 *   - No silent degradation — anything that cannot be canonicalized is
 *     surfaced (console.warn) but never silently dropped or rewritten.
 *
 * The live preview (player/styles.ts) reads ENGINE state directly and is
 * intentionally NOT affected by this module.
 */

import { ADJUSTMENT_DEFS, findOwnedAdjustment } from "../../engine/adjustment-effects";
import type { KeyframeTrack } from "../../engine/engine-core";
import { KEYFRAME_PROPERTY_ALIASES, EFFECT_PARAM_KEY_PREFIX, MASK_TRACK_KEY_PREFIX } from "./types";
import type { ExportClip, ExportKeyframeTrack, ExportKeyframe } from "./types";

// ─── Canonical keyframe canonicalization ─────────────────────────────────────

/**
 * Value scale factors for canonical percent-unit properties. Canonical
 * representation for these is a 0..1 factor (native convention); the editor
 * stores 0-100 percent.
 */
const PERCENT_SCALE: Record<string, number> = {
  opacity: 0.01,
  scaleX: 0.01,
  scaleY: 0.01,
  anchorX: 0.01,
  anchorY: 0.01,
  cropTop: 0.01,
  cropRight: 0.01,
  cropBottom: 0.01,
  cropLeft: 0.01,
};

/**
 * Canonical pixel/degree/ratio properties that flow through unchanged. These
 * are already the canonical names (or arrive via KEYFRAME_PROPERTY_ALIASES
 * with no value scaling).
 */
const PASSTHROUGH_PROPERTIES = new Set(["x", "y", "rotate"]);

/**
 * Editor properties that are part of the canonical name set but whose VALUE
 * convention is intentionally deferred:
 *   - volume, playbackRate, timeRemap — audio/timing properties. Volume
 *     normalization + automation is Phase 1A. Per the phase plan, audio is
 *     canonicalized atomically; converting volume keyframes (percent) to
 *     canonical ratio (0..1) now, without the reader, would split the audio
 *     canonicalization across phases. Pass through unchanged so no data is
 *     lost from the snapshot; the Phase 1A writer + reader handle it together.
 *
 * These are known properties, so they pass through WITHOUT a warning (they
 * are not unknown — they are deliberately deferred).
 */
const DEFERRED_PASSTHROUGH_PROPERTIES = new Set(["volume", "playbackRate", "timeRemap"]);

/**
 * Canonicalize a clip's keyframe tracks.
 *
 * Editor track names/units → canonical track names/units, per
 * KEYFRAME_PROPERTY_ALIASES and the canonical contract in types.ts.
 *
 * Special cases:
 *   - `scale` expands to BOTH scaleX and scaleY (uniform). An explicit
 *     scaleX/scaleY track wins over the expanded value (explicit beats
 *     derived).
 *   - Adjustment tracks (blur/brightness/contrast/saturation) map to
 *     `effect.{effectId}.{param}` (EFFECT_PARAM_KEY_PREFIX). If the clip
 *     has a matching appliedEffect, its id is reused. If NO matching effect
 *     exists, the keyframes are surfaced with a console.warn and passed
 *     through under the original name — they are never silently dropped and
 *     never used to synthesize a new rendering behavior.
 *
 * @param clipId      owning clip id (for warnings only)
 * @param propMap     editor keyframe tracks, keyed by editor property name
 * @param snapshotClip the canonical snapshot clip (for appliedEffects lookup)
 * @returns canonical keyframe tracks keyed by canonical property name
 */
export function canonicalizeClipKeyframes(
  clipId: string,
  propMap: Record<string, KeyframeTrack>,
  snapshotClip?: ExportClip,
  canvasWidth: number = 1920,
  canvasHeight: number = 1080,
): Record<string, ExportKeyframeTrack> {
  const out: Record<string, ExportKeyframeTrack> = {};

  // Track which canonical slots were derived from the `scale` expansion, so
  // explicit scaleX/scaleY tracks can overwrite them (precedence).
  const expandedFromScale = new Set<string>();

  const emit = (name: string, track: KeyframeTrack, scale: number) => {
    const toNumber = (v: unknown): number =>
      typeof v === "number" ? v : Number(v) || 0;
    out[name] = {
      property: name,
      keyframes: track.keyframes.map((k) => ({
        id: k.id,
        time: k.time,
        value: scale === 1 ? k.value : toNumber(k.value) * scale,
        interpolation: (k.outgoingInterpolation ?? k.interpolation) as unknown as ExportKeyframe["interpolation"],
        // Bezier handles, per-segment interpolation, and preset refs are
        // preserved end-to-end (never silently discard handles/presets).
        ...(k.handles ? { handles: k.handles } : {}),
        ...(k.outgoingInterpolation ? { outgoingInterpolation: k.outgoingInterpolation } : {}),
        ...(k.incomingInterpolation ? { incomingInterpolation: k.incomingInterpolation } : {}),
        ...(k.outHandle ? { outHandle: k.outHandle } : {}),
        ...(k.inHandle ? { inHandle: k.inHandle } : {}),
        ...(k.presetRef ? { presetId: k.presetRef.id, ...(k.presetRef.params ? { presetParams: k.presetRef.params } : {}) } : {}),
      })),
      defaultValue: scale === 1 ? toNumber(track.defaultValue) : toNumber(track.defaultValue) * scale,
      ...(track.valueTypeName ? { valueTypeName: track.valueTypeName } : {}),
    };
  };

  // Pass 1: `scale` → scaleX + scaleY (uniform, percent → factor).
  const scaleTrack = propMap["scale"];
  if (scaleTrack) {
    emit("scaleX", scaleTrack, PERCENT_SCALE.scaleX);
    emit("scaleY", scaleTrack, PERCENT_SCALE.scaleY);
    expandedFromScale.add("scaleX");
    expandedFromScale.add("scaleY");
  }

  // Pass 2: every other property.
  for (const [prop, track] of Object.entries(propMap)) {
    if (prop === "scale") continue;
    if (!track) continue;

    // 1. Legacy alias renames (positionX → x, positionY → y, rotation → rotate).
    const alias = KEYFRAME_PROPERTY_ALIASES[prop];
    if (alias && alias !== "scale") {
      emit(alias, track, 1);
      continue;
    }

    // 2. Canonical percent-unit properties (÷100 → 0..1 factor).
    if (prop in PERCENT_SCALE) {
      // Explicit scaleX/scaleY overrides the `scale`-derived slot.
      if (expandedFromScale.has(prop)) expandedFromScale.delete(prop);
      emit(prop, track, PERCENT_SCALE[prop] as number);
      continue;
    }

    // 3. Canonical passthrough properties (x/y/rotate).
    if (PASSTHROUGH_PROPERTIES.has(prop)) {
      emit(prop, track, 1);
      continue;
    }

    // 4. Adjustment tracks → effect.{effectId}.{param}.
    if (prop in ADJUSTMENT_DEFS) {
      if (!snapshotClip) {
        console.warn(
          `[Snapshot] adjustment keyframe "${prop}" for clip "${clipId}" has no snapshot clip — preserving original track`,
        );
        emit(prop, track, 1);
        continue;
      }
      const def = ADJUSTMENT_DEFS[prop] as { kind: string; paramKey: string };
      // Resolve the instance the quick-Adjustments writer owns for this kind.
      // A bare `find((e) => e.kind === def.kind)` would also match a generic
      // same-kind instance applied from the Effects tab, which would attribute
      // the adjustment's keyframes to the wrong instance — and, when both
      // exist, silently animate the generic one in native export.
      const effect =
        findOwnedAdjustment(snapshotClip.appliedEffects, def.kind) ??
        snapshotClip.appliedEffects.find((e) => e.kind === def.kind);
      if (effect) {
        emit(`${EFFECT_PARAM_KEY_PREFIX}${effect.id}.${def.paramKey}`, track, 1);
      } else {
        // No matching effect instance → surface and preserve, never drop,
        // never synthesize a new rendering behavior.
        console.warn(
          `[Snapshot] adjustment keyframe "${prop}" for clip "${clipId}" has no applied effect of kind "${def.kind}" — preserving original track; the keyframes will not animate in native export`,
        );
        emit(prop, track, 1);
      }
      continue;
    }

    // 5. Known but deliberately deferred properties (audio/timing) — pass
    //    through unchanged, no warning (they are not unknown).
    if (DEFERRED_PASSTHROUGH_PROPERTIES.has(prop)) {
      emit(prop, track, 1);
      continue;
    }

    // 5.5 Canonical effect-parameter tracks ("effect.{effectId}.{param}") —
    //     already in canonical form (produced by the property registry /
    //     generic effect stopwatches). Pass through without warning; the
    //     native effect evaluator consumes them per frame.
    if (prop.startsWith(EFFECT_PARAM_KEY_PREFIX)) {
      emit(prop, track, 1);
      continue;
    }

    // 5.6 Mask property and tracking channels ("mask.{maskId}.{prop}"):
    //     Scale canvas pixels / percents into normalized native fractions (0..1).
    if (prop.startsWith(MASK_TRACK_KEY_PREFIX)) {
      const parts = prop.split(".");
      const channel = parts.slice(2).join(".");
      let scale = 1;
      if (channel === "opacity") {
        scale = 0.01;
      } else if (
        channel === "feather" ||
        channel === "feather_norm" ||
        channel === "expansion" ||
        channel === "expansion_norm"
      ) {
        scale = canvasWidth > 0 ? 1 / canvasWidth : 1;
      } else if (channel === "positionX" || channel === "x") {
        scale = canvasWidth > 0 ? 1 / canvasWidth : 1;
      } else if (channel === "positionY" || channel === "y") {
        scale = canvasHeight > 0 ? 1 / canvasHeight : 1;
      } else if (channel === "scaleX" || channel === "width") {
        scale = canvasWidth > 0 ? 1 / canvasWidth : 1;
      } else if (channel === "scaleY" || channel === "height") {
        scale = canvasHeight > 0 ? 1 / canvasHeight : 1;
      } else if (channel === "cornerRadius" || channel === "corner_radius") {
        scale = canvasWidth > 0 ? 2 / canvasWidth : 1;
      } else {
        scale = 1;
      }
      emit(prop, track, scale);
      continue;
    }

    // 6. Unknown property — surface and preserve (no silent drop).
    console.warn(
      `[Snapshot] unknown keyframe property "${prop}" for clip "${clipId}" — preserving original track; native export will ignore it`,
    );
    emit(prop, track, 1);
  }

  return out;
}

// ─── Crop canonicalization ───────────────────────────────────────────────────

/** Canonical crop detail keys — fractions 0..1 (native convention). */
const CANONICAL_CROP_DETAIL_KEYS = [
  "cropTop",
  "cropRight",
  "cropBottom",
  "cropLeft",
] as const;

/**
 * Canonicalize clip details in place (mutates and returns the same object):
 *   - New-format crop (cropTop/Right/Bottom/Left, editor percent 0-100)
 *     → ÷100 → canonical fractions 0..1.
 *   - Legacy `details.crop` object ({x, y, width, height}, source pixels)
 *     → canonical fractions, computed against the source dimensions
 *     (details.width/height, falling back to snapshot canvas dims).
 *   - The legacy `details.crop` field is then REMOVED (one canonical
 *     representation; runtime consumes only crop* fractions).
 *
 * @returns the same (mutated) details object for chaining.
 */
export function canonicalizeCropDetails(
  details: Record<string, unknown>,
  snapshotWidth: number,
  snapshotHeight: number,
): Record<string, unknown> {
  const hasNewFormat = CANONICAL_CROP_DETAIL_KEYS.some(
    (k) => typeof details[k] === "number",
  );

  if (hasNewFormat) {
    for (const key of CANONICAL_CROP_DETAIL_KEYS) {
      const value = details[key];
      if (typeof value === "number") {
        details[key] = value / 100;
      }
    }
  } else {
    const oldCrop = details.crop;
    if (oldCrop && typeof oldCrop === "object") {
      const c = oldCrop as { x?: number; y?: number; width?: number; height?: number };
      const srcW =
        typeof details.width === "number"
          ? (details.width as number)
          : snapshotWidth;
      const srcH =
        typeof details.height === "number"
          ? (details.height as number)
          : snapshotHeight;

      const x = typeof c.x === "number" ? c.x : 0;
      const y = typeof c.y === "number" ? c.y : 0;
      const w = typeof c.width === "number" ? c.width : srcW;
      const h = typeof c.height === "number" ? c.height : srcH;

      details.cropTop = y / srcH;
      details.cropRight = (srcW - (x + w)) / srcW;
      details.cropBottom = (srcH - (y + h)) / srcH;
      details.cropLeft = x / srcW;
    }
  }

  // One canonical representation — legacy format never flows into the runtime.
  if ("crop" in details) {
    delete details.crop;
  }

  return details;
}