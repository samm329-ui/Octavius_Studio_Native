// Part 2 of the split module (mechanical; logic unchanged).
import type { MaskCombineMode, MaskPoint, MaskShape, MaskType } from "./part_01";


export interface Mask {
  id: string;
  name: string;
  enabled: boolean;
  type: MaskType;
  // Shape parameters
  shape: MaskShape;
  // For oval/ellipse
  centerX: number;
  centerY: number;
  radiusX: number;
  radiusY: number;
  // For rectangle
  x: number;
  y: number;
  width: number;
  height: number;
  cornerRadius: number;
  // For custom (pen tool)
  points: MaskPoint[];
  closed: boolean;
  // Mask properties
  rotation?: number;
  feather: number;
  opacity: number;
  expansion: number;
  inverted: boolean;
  /** How this mask combines with earlier masks. Absent = `lighten` (legacy union). */
  combine?: MaskCombineMode;
  /** Optional structured path keyframes for vertex-wise pen animation */
  pathKeyframes?: Array<{
    id: string;
    time: number;
    points: MaskPoint[];
    closed?: boolean;
    interpolation?: string;
  }>;
  /** Interactive prompt points for intelligent segmentation (normalized 0..1 or canvas coords) */
  promptPoints?: Array<{
    x: number;
    y: number;
    positive: boolean;
  }>;
  /**
   * Additive matte-source contract. When `matteSetId` is present the native
   * runtime resolves a per-frame matte for that set and the matte replaces
   * this entry's raw shape coverage (geometry is kept for the editor/preview,
   * never silently substituted at render time). Absent = geometry mask, which
   * is byte-compatible with every existing project.
   */
  matteSetId?: string;
  /** Matte set revision the mask was authored against. Absent = current set. */
  matteVersion?: number;
  /** Native project asset storage already contains this immutable matte version. */
  matteStorage?: "native";
  /** Logical mask-asset identity (diagnostics/registry); optional. */
  matteAssetId?: string;
  /** Reusable project mask asset reference ID for multi-effect sharing. */
  maskAssetId?: string;
  /** Source timestamp in microseconds; defaults to the clip-local frame time. */
  mattePtsUs?: number;
  /**
   * Which clock `mattePtsUs`/the implicit timestamp lives in. Default `clip`
   * (display-relative), matching the native evaluator's byte-compatible
   * default. Rotoscope sets should select `source`.
   */
  matteTimeDomain?: "clip" | "source" | "timeline";
  /** Contractual matte dimensions; a mismatch with the provider frame is an error. */
  matteWidth?: number;
  matteHeight?: number;
  matteFormat?: "r8" | "r16f";
  /** `coverage` (1 = included, default) or `inverted` (1 = excluded). */
  matteAlpha?: "coverage" | "inverted";
  /** Behaviour when the requested matte frame is absent. Default `fail`. */
  missingMatte?: "fail" | "transparent" | "opaque";
}

export interface CustomMaskSegment {
  x: number;
  y: number;
  type: "line" | "curve";
  cp1x?: number;
  cp1y?: number;
  cp2x?: number;
  cp2y?: number;
}

export interface ClipMasks {
  masks: Mask[];
  activeMaskId: string | null;
}

// ─── ID generation ─────────────────────────────────────────────────────────────

export let idCounter = 0;
export function nanoid(): string {
  if (typeof crypto !== "undefined" && crypto.randomUUID) {
    return crypto.randomUUID().replace(/-/g, "").slice(0, 21);
  }
  return `id_${Date.now()}_${++idCounter}_${Math.random().toString(36).slice(2, 9)}`;
}

/**
 * Mint a collision-resistant id for an EFFECT INSTANCE.
 *
 * The retired sites minted `${kind}_${Date.now()}`. Two effects created
 * inside the same millisecond therefore shared an id — and the engine's
 * `UPDATE_EFFECT` reducer drops an effect whose id already exists, so the
 * user's second effect was silently lost.
 *
 * The instance id is also the keyframe address (`effect.{id}.{paramPath}`),
 * the removal key and the export identity, so it must stay stable for the
 * life of the instance.
 *
 * The `effect_` prefix is deliberate: the adjustment module owns instances
 * whose id starts with `{kind}_` (see `adjustment-effects.ts`), so a generic
 * effect must NOT carry that prefix — otherwise an adjustment write can
 * capture and rewrite an unrelated generic effect of the same kind.
 *
 * The `factory` parameter makes the id deterministic in tests.
 */
export function newEffectId(kind: string, factory: () => string = nanoid): string {
  return `effect_${kind}_${factory()}`;
}

// ─── Factories ────────────────────────────────────────────────────────────────


export const MAX_HISTORY = 10;
export const EDIT_MUTATION_COMMANDS: ReadonlySet<string> = new Set([
  "SPLIT_CLIP", "TRIM_CLIP", "TRIM_CLIP_EDGE", "MOVE_CLIP", "CLONE_CLIP", "CLONE_CLIP_TO_NEW_LANE",
  "DELETE_CLIP", "ADD_CLIP", "UPDATE_CLIP", "LINK_CLIPS", "UNLINK_CLIPS",
  "MERGE_CLIPS", "UNMERGE_CLIP", "ADD_TRACK", "REMOVE_TRACK", "UPDATE_TRACK", "SET_TRACK_EFFECTS", "SET_PROJECT_MASTER_VOLUME",
  "INSERT_TRACK_ABOVE", "INSERT_TRACK_BELOW", "APPLY_TRANSITION", "REMOVE_TRANSITION",
  "APPLY_EFFECT", "REMOVE_EFFECT", "TOGGLE_EFFECT", "RIPPLE_DELETE", "UNDO", "REDO", "LOAD_PROJECT",
  "SET_SEQUENCE_SETTINGS", "SET_PROJECT_NAME",
]);

export interface SubscribeOptions {
  skipPlayhead?: boolean;
  name?: string;
}
