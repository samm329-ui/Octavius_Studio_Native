/**
 * render/export/types.ts — Export pipeline type definitions
 *
 * All types for the local MP4 export system.
 * The FrameEncoder interface allows swapping PNG-per-frame for WebCodecs
 * or FFmpeg streaming encoders without changing the export controller.
 */

import type { TransitionParams } from "../../transitions/params";

// ─── Export Snapshot ────────────────────────────────────────────────────────

/**
 * Current snapshot format version. Bump when ExportSnapshot shape changes.
 *
 * v2 — contract freeze: canonical keyframe property names, canonical audio
 * block, canonical crop, canonical mask, canonical effect-param keys.
 */
export const SNAPSHOT_VERSION = 2;
/** Current evaluator logic version. Bump when evaluation semantics change. */
export const EVALUATOR_VERSION = 1;

// ─── Canonical render contract ──────────────────────────────────────────────
//
// These names are the SINGLE source of truth shared with the native runtime
// (see native-export-runtime/crates/snapshot/src/project_state.rs). The
// snapshot writer emits ONLY these names. Runtime rendering consumes ONLY
// these names. Legacy editor names are migrated at the writer boundary and
// never flow into the snapshot.

/** Canonical keyframe property names (written to keyframesByClip). */
export const CANONICAL_KEYFRAME_PROPERTIES = {
  opacity: "opacity",
  x: "x",
  y: "y",
  scaleX: "scaleX",
  scaleY: "scaleY",
  rotate: "rotate",
  anchorX: "anchorX",
  anchorY: "anchorY",
  volume: "volume",
  cropTop: "cropTop",
  cropRight: "cropRight",
  cropBottom: "cropBottom",
  cropLeft: "cropLeft",
  blur: "blur",
  brightness: "brightness",
  contrast: "contrast",
  saturation: "saturation",
  timeRemap: "timeRemap",
} as const;

export type CanonicalKeyframeProperty =
  (typeof CANONICAL_KEYFRAME_PROPERTIES)[keyof typeof CANONICAL_KEYFRAME_PROPERTIES];

/**
 * Legacy editor property names → canonical names. Migration ONLY — the writer
 * maps these at the boundary so legacy tracks keep working without changing
 * the runtime. `scale` expands to both scaleX and scaleY (uniform scale).
 */
export const KEYFRAME_PROPERTY_ALIASES: Record<string, string> = {
  positionX: "x",
  positionY: "y",
  rotation: "rotate",
  scale: "scale", // writer expands to scaleX + scaleY
};

/** Canonical audio block keys (clip.details.audio). */
export const CANONICAL_AUDIO_KEYS = {
  volume: "volume", // 0..1 (native convention)
  fadeInMs: "fadeInMs",
  fadeOutMs: "fadeOutMs",
  playbackRate: "playbackRate",
  muted: "muted",
} as const;

/** Canonical crop keys (clip.details.crop, fractions 0..1). */
export const CANONICAL_CROP_KEYS = {
  top: "cropTop",
  right: "cropRight",
  bottom: "cropBottom",
  left: "cropLeft",
} as const;

/** Canonical mask keys (clip.details.mask). */
export const CANONICAL_MASK_KEYS = {
  type: "type", // "oval" | "rect" | "custom"
  feather: "feather", // px
  path: "path", // custom polygon: [[x,y], ...] fractions 0..1
} as const;

/** Canonical effect-param keyframe convention: `effect.{effectId}.{param}`. */
export const EFFECT_PARAM_KEY_PREFIX = "effect.";

/**
 * Canonical mask-tracking keyframe convention: `mask.{maskId}.{a|b|c|d|tx|ty}`.
 * Six scalar tracks hold the seed→frame affine in element-fraction space, so
 * the f64-only snapshot keyframe format can carry the tracker output.
 */
export const MASK_TRACK_KEY_PREFIX = "mask.";

export interface ExportSnapshot {
  /** Snapshot format version — used for backward compatibility checks. */
  readonly version: number;
  /** Evaluator logic version — cache key component, prevents stale evaluations. */
  readonly evaluatorVersion: number;
  /** Scene-level revision counter — increments when clips are added/removed/reordered. */
  readonly sceneRevision: number;
  id: string;
  name: string;
  fps: number;
  width: number;
  height: number;
  durationMs: number;
  startFrame: number;
  endFrame: number;
  totalFrames: number;
  background: { type: "color" | "image"; value: string };
  tracks: ExportTrack[];
  clips: ExportClip[];
  transitions: ExportTransition[];
  keyframesByClip: Record<string, Record<string, ExportKeyframeTrack>>;
  fonts: { name: string; postScriptName: string; url?: string }[];
  globalGrading: { enabled: boolean; params: Record<string, unknown> };
  /** Master gain applied post-mix (live playback + export). Absent = 1. */
  master_volume?: number;
}

export interface ExportTrack {
  id: string;
  type: "video" | "audio" | "text" | "caption" | "overlay" | "motion-graphic";
  group: "subtitle" | "text" | "video" | "audio";
  name: string;
  order: number;
  locked: boolean;
  muted: boolean;
  hidden: boolean;
  clipIds: string[];
  /** Track solo (audio lanes). Mute always wins over solo. Absent = false. */
  solo?: boolean;
  /** Track-scoped insert chain (Core Console slots + track rack). Ordered. */
  effects?: { id: string; kind: string; params: Record<string, unknown>; enabled: boolean }[];
  /** Audio channel format: "stereo" | "mono" | "adaptive" | "5.1". Absent = stereo. */
  format?: "stereo" | "mono" | "adaptive" | "5.1";
}

export interface ExportClip {
  id: string;
  type:
    | "video"
    | "audio"
    | "image"
    | "text"
    | "caption"
    | "transition"
    | "shape"
    | "overlay"
    | "colormatte"
    | "adjustment"
    | "motion-graphic";
  trackId: string;
  name: string;
  display: { from: number; to: number };
  trim: { from: number; to: number };
  transform: {
    x: number;
    y: number;
    scaleX: number;
    scaleY: number;
    rotate: number;
    opacity: number;
    flipX: boolean;
    flipY: boolean;
    anchorX: number;
    anchorY: number;
  };
  details: Record<string, unknown>;
  appliedEffects: { id: string; kind: string; params: Record<string, unknown>; enabled: boolean }[];
  keyframeIds: string[];
  sourceFps?: number;
  sourceDuration?: number;
  /** True if this is a merged compound clip */
  isMerged?: boolean;
  /** Immediate children of this merge (originals or other merged clips) */
  mergedClipData?: ExportClip[];
}

export interface ExportTransition {
  id: string;
  kind: string;
  /** Canonical family (single source of truth: transitions/family-map.ts). */
  family: string;
  /** Shader program key used to render this transition (equals kind in JS). */
  shader: string;
  outgoingClipId: string;
  incomingClipId: string | null;
  durationMs: number;
  alignment: "center" | "start" | "end";
  easing: "linear" | "ease-in" | "ease-out" | "ease-in-out" | "ease-in-out-cubic";
  /** Raw caller-supplied controls, as typed in project state. */
  params: TransitionParams;
  /** Defaults merged with overrides — the exact controls the renderer must use. */
  resolvedControls: Record<string, number>;
  reverse: boolean;
  /** Editor placement: IN (fade in from black), OUT (fade out to black), BETWEEN. */
  placement?: "IN" | "OUT" | "BETWEEN";
}

/**
 * Canonical exported keyframe. Numeric tracks stay numbers; discrete/color
 * domains serialize their raw value. Bezier handles and per-segment
 * interpolation are preserved end-to-end (spec §Phase 7 — never discard
 * handles).
 */
export type ExportKeyValue = number | string | boolean;
export type ExportKeyframeInterpolation =
  | "linear"
  | "bezier"
  | "hold"
  | "ease-in"
  | "ease-out"
  | "ease-in-out"
  | "preset"
  // Legacy spellings kept so old snapshots still validate:
  | "ease"
  | "step";

export interface ExportKeyframeHandle {
  in: [number, number];
  out: [number, number];
}

export interface ExportKeyframe {
  id: string;
  time: number;
  value: ExportKeyValue;
  interpolation: ExportKeyframeInterpolation;
  /** Legacy whole-keyframe bezier handles (editor format). */
  handles?: ExportKeyframeHandle;
  /** Explicit outgoing interpolation for the segment starting here. */
  outgoingInterpolation?: ExportKeyframeInterpolation;
  /** Explicit incoming interpolation for the segment ending here. */
  incomingInterpolation?: ExportKeyframeInterpolation;
  /** Per-segment outgoing bezier handle [dx, dy]. */
  outHandle?: [number, number];
  /** Per-segment incoming bezier handle [dx, dy]. */
  inHandle?: [number, number];
  /** Preset-based easing for the segment starting here (when interpolation/outgoingInterpolation === "preset"). */
  presetId?: string;
  presetParams?: Record<string, number>;
}

export interface ExportKeyframeTrack {
  property: string;
  keyframes: ExportKeyframe[];
  defaultValue: number;
  /** Value domain hint ("number" | "color" | "boolean" | "enum"). */
  valueTypeName?: string;
}

// ─── Export Stages ──────────────────────────────────────────────────────────

export type ExportStage =
  | "preparing"
  | "loading-fonts"
  | "rendering-frames"
  | "rendering-audio"
  | "muxing-mp4"
  | "done"
  | "error";

// ─── Export Options ─────────────────────────────────────────────────────────

export interface ExportOptions {
  fps: number;
  width: number;
  height: number;
  quality: "low" | "medium" | "high";
  markIn: number | null;
  markOut: number | null;
}

// ─── Export Progress ────────────────────────────────────────────────────────

export interface ExportProgress {
  stage: ExportStage;
  progress: number; // 0–1
  currentFrame: number;
  totalFrames: number;
  elapsedMs: number;
  estimatedRemainingMs: number;
  detail: string;
}

// ─── Export Result ──────────────────────────────────────────────────────────

export interface ExportResult {
  blob: Blob;
  url: string;
  filename: string;
  durationMs: number;
  width: number;
  height: number;
}

// ─── Frame Encoder Interface ────────────────────────────────────────────────

/**
 * Pluggable frame encoder interface.
 * v1 uses PngFrameEncoder (temporary — high memory for long videos).
 * Future: WebCodecsH264Encoder, FFmpegStreamingEncoder.
 * Swapping implementations requires zero changes to the export controller.
 */
export interface FrameEncoder {
  init(width: number, height: number, fps: number): Promise<void>;
  encodeFrame(canvas: HTMLCanvasElement): Promise<void>;
  finalize(): Promise<Blob[]>; // Returns array of encoded frames (PNG blobs for v1)
}

// ─── Snapshot Engine State (internal) ───────────────────────────────────────

/**
 * Represents engine state derived from the snapshot.
 * Used by SnapshotProvider to shadow useEngineSelector calls
 * inside the isolated React root.
 */
/** Font record accepted from the engine/editor. Runtime font data is keyed by
 *  the engine-canonical `family`; `name` is the legacy alias. The snapshot
 *  writer emits the resolved family (`family ?? name`) as the snapshot's
 *  `name`. */
export interface ExportFont {
  name?: string;
  family?: string;
  postScriptName: string;
  url?: string;
}

export interface SnapshotEngineState {
  id: string;
  name: string;
  rootSequenceId: string;
  sequences: Record<string, {
    id: string;
    name: string;
    duration: number;
    fps: number;
    canvas: { width: number; height: number };
    trackIds: string[];
    background: { type: "color" | "image"; value: string };
  }>;
  tracks: Record<string, {
    id: string;
    type: string;
    group: string;
    name: string;
    order: number;
    locked: boolean;
    muted: boolean;
    hidden: boolean;
    clipIds: string[];
  }>;
  clips: Record<string, ExportClip>;
  transitions: Record<string, ExportTransition>;
  keyframesByClip: Record<string, Record<string, ExportKeyframeTrack>>;
  fonts: ExportFont[];
  compactFonts: ExportFont[];
  globalGrading: { enabled: boolean; params: Record<string, unknown> };
  background: { type: "color" | "image"; value: string };
  ui: {
    playheadTime: number;
    isPlaying: boolean;
    markIn: number | null;
    markOut: number | null;
    canvasWidth: number;
    canvasHeight: number;
  };
}
