// Part 1 of the split module (mechanical; logic unchanged).
import type { MediaProbeResult, DecodeStrategy, PersistStatus } from "../../../media/types";
import type { PreviewGuideState } from "../../../scene/guides/types";
import type { TransitionParams } from "../../../transitions/params";
import type { Keyframe, KeyframeTrack } from "../../keyframe-engine";


export interface Project {
  id: string;
  name: string;
  version: number;
  rootSequenceId: string;
  sequences: Record<string, Sequence>;
  tracks: Record<string, Track>;
  clips: Record<string, Clip>;
  assets: Record<string, unknown>;
  effects: Record<string, unknown>;
  transitions: Record<string, Transition>;
  captions: Record<string, unknown>;
  keyframes: Record<string, unknown>;
  markers: Record<string, unknown>;
  ui: UIState;
  // ── Upload/Files State ─────────────────────────────────────────────────────
  uploads: UploadedFile[];
  folders: ProjectFolder[];
  mediaAssets: MediaAsset[];
  showUploadModal: boolean;
  // ── Data State (Fonts) ────────────────────────────────────────────────────
  fonts: FontData[];
  // ── Keyframe State ────────────────────────────────────────────────────────
  keyframesByClip: Record<string, Record<string, KeyframeTrack>>;
  // ── Runtime Refs (non-serializable) ───────────────────────────────────────
  // Phase 4: `playerRef` is gone with the Remotion player — the native clock
  // owns time, mirrored into ui.playheadTime. `sceneMoveableRef` is UI
  // geometry and stays.
  sceneMoveableRef: unknown;
  background: { type: "color" | "image"; value: string };
  viewTimeline: boolean;
  // ── Markers ─────────────────────────────────────────────────────────────────
  timelineMarkers: TimelineMarker[];
  // ── Global Color Grading ──────────────────────────────────────────────────
  globalGrading: GlobalGradingState;
  /**
   * Master gain applied post-mix (live playback + export), 1 = unity.
   * Optional on load for backward compatibility with pre-masterVolume projects.
   */
  masterVolume?: number;
}

export interface GlobalGradingState {
  enabled: boolean;
  params: Record<string, unknown>;
}

export interface UploadedFile {
  id: string;
  fileName: string;
  filePath: string;
  fileSize: number;
  contentType: string;
  type: "video" | "image" | "audio" | "adjustment" | "colormatte";
  objectUrl: string;
  file?: File;
  status: "completed" | "uploading" | "failed";
  progress: number;
  createdAt: number;
  duration?: number;
  width?: number;
  height?: number;
  fps?: number;
  color?: string;
  folderId?: string | null;
  // ── Universal Import System (Phase 2a additive fields) ──
  probe?: MediaProbeResult;
  persistStatus?: PersistStatus;
  assetRef?: string;
  decodeStrategy?: DecodeStrategy;
  // ── Browser Agent native-master (D3) ──
  nativePath?: string;
  sourceUrl?: string;
  licenseStatus?: string;
  licenseUrl?: string;
}

export interface ProjectFolder {
  id: string;
  name: string;
  createdAt: number;
}

export interface MediaAsset {
  id: string;
  name: string;
  kind: "video" | "image" | "audio";
  duration?: number;
  width?: number;
  height?: number;
  fps?: number;
  // ── Universal Import System (Phase 2a additive fields) ──
  probe?: MediaProbeResult;
  persistStatus?: PersistStatus;
  assetRef?: string;
  decodeStrategy?: DecodeStrategy;
  // ── Browser Agent native-master (D3) ──
  nativePath?: string;
  sourceUrl?: string;
  licenseStatus?: string;
  licenseUrl?: string;
}

export interface FontData {
  /** Engine-canonical family name. Mirrors the export snapshot's required
   *  `name` field; UI grouping is derived from this value. */
  name: string;
  postScriptName: string;
  url?: string;
  category?: string;
  /** UI-only thumbnail metadata; stripped by the snapshot writer. */
  preview?: string;
}

// Keyframe/KeyframeTrack are imported from ./keyframe-engine (canonical
// definitions). The previous local duplicates used a divergent interpolation
// union ("ease"/"step") that no runtime code produced or consumed.

export interface Sequence {
  id: string;
  name: string;
  /** Total timeline duration in milliseconds */
  duration: number;
  /** Timeline frame rate — all clips are conformed to this FPS */
  fps: number;
  canvas: { width: number; height: number };
  trackIds: string[];
  background: { type: "color" | "image"; value: string };
}

export interface Track {
  id: string;
  type: "video" | "audio" | "text" | "caption" | "overlay" | "motion-graphic";
  group: "subtitle" | "text" | "video" | "audio";
  name: string;
  order: number;
  locked: boolean;
  muted: boolean;
  hidden: boolean;
  clipIds: string[];
  /**
   * Stable identity for video/audio track pairing (e.g. V2 <-> A2).
   * This is NOT derived from track names — names are a UI concern and may be
   * renamed freely. The pairing is authoritative via pairedTrackId.
   */
  /** Audio channel format on an audio lane (Premiere Add Tracks → Mono / Stereo / 5.1 / Adaptive). Absent on non-audio lanes and on legacy stereo lanes (undefined ≈ stereo). */
  format?: "stereo" | "mono" | "adaptive" | "5.1";
  pairedTrackId?: string;
  /** Track solo. Audible iff no track is soloed project-wide, or this track is soloed. Mute always wins. Absent = false. */
  solo?: boolean;
  /** Track-scoped insert chain (Core Console slots + the track rack). Ordered. Absent = empty. */
  appliedEffects?: AppliedEffect[];
}

/**
 * Origin of an audio clip's source material. Stored on the clip's details as
 * `audioSourceType`. Used to distinguish extracted companions (from video),
 * standalone imports, and future generated/voiceover/imported sources so
 * features like Replace Audio / Relink / Detach can act on the right clips.
 */
export type AudioSourceType =
  | "extracted"
  | "standalone"
  | "generated"
  | "voiceover"
  | "imported";

export interface Clip {
  id: string;
  type: "video" | "audio" | "image" | "text" | "caption" | "transition" | "shape" | "overlay" | "colormatte" | "adjustment" | "motion-graphic";
  trackId: string;
  assetId?: string;
  name: string;
  /** Timeline position in milliseconds — when the clip starts/ends on the timeline */
  display: { from: number; to: number };
  /** Source media position in milliseconds — which part of the source to play */
  trim: { from: number; to: number };
  transform: Transform;
  details: Record<string, unknown>;
  /** Applied effects — each effect has id, kind, params, enabled */
  appliedEffects: AppliedEffect[];
  effectIds: string[];
  keyframeIds: string[];
  metadata?: Record<string, unknown>;
  /** Group ID for linked clips. Clips sharing the same linkGroupId move/enable together. */
  /** True when this clip was created by the rotoscope panel. */
  isRotoscopeSubject?: boolean;
  /** Track id of the source video this rotoscoped subject was derived from. */
  rotoscopeSourceTrackId?: string;
  /** Id of the browser-native matte set persisted in IndexedDB for this clip. */
  rotoscopeMatteSetId?: string;
  /** Monotonic version of the matte set; bumped on every apply/refinement. */
  rotoscopeMatteVersion?: number;
  /** matte quality stamp computed by the editor at apply time */
  rotoscopeMatteQuality?: "clean" | "incomplete";
  linkGroupId?: string;
  /** Source media frame rate (e.g., 24, 30, 60). Used for frame-accurate conform on mixed-FPS timelines. */
  sourceFps?: number;
  /** Original media duration in seconds (before any trim). */
  sourceDuration?: number;
  /**
   * Soft recovery bounds (ms, source time) captured at clip creation.
   * Normal edge-drag trimming may only reveal/hide source within
   * [insertionIn, insertionOut]. Advanced recovery (Shift / "Expand to
   * Master Source") may reach the full hard bound [0, sourceDuration*1000].
   * Defaults: insertionIn = 0, insertionOut = sourceDuration*1000.
   */
  insertionIn?: number;
  /** @see insertionIn — soft upper bound (ms). */
  insertionOut?: number;
  /** Clip label color (e.g. "aqua", "blue", etc.) */
  label?: string;
  /** True if this is a merged compound clip */
  isMerged?: boolean;
  /** Immediate children of this merge (originals or other merged clips) */
  mergedClipData?: Clip[];
}

export interface Transform {
  x: number;
  y: number;
  scaleX: number;
  scaleY: number;
  rotate: number;
  /** 0–1. This is the single canonical opacity location. Never write to details.opacity. */
  opacity: number;
  flipX: boolean;
  flipY: boolean;
  /** 0–1 normalized anchor X for rotation/scale pivot. 0.5 = center. */
  anchorX: number;
  /** 0–1 normalized anchor Y for rotation/scale pivot. 0.5 = center. */
  anchorY: number;
}

// ─── Transition Types ────────────────────────────────────────────────────────

export type TransitionPlacement = "IN" | "OUT" | "BETWEEN";

export interface Transition {
  id: string;
  kind: string;
  outgoingClipId: string;
  incomingClipId: string | null;  // null = edge transition (fade in/out)
  /** Explicit placement: IN (clip entrance), OUT (clip exit), BETWEEN (two clips). */
  placement: TransitionPlacement;
  durationMs: number;
  alignment: "center" | "start" | "end";
  easing: "linear" | "ease-in" | "ease-out" | "ease-in-out" | "ease-in-out-cubic";
  params: TransitionParams;
  reverse: boolean;
  handles: {
    leftAvailableMs: number;
    rightAvailableMs: number;
    warning: boolean;
  };
}

/**
 * A source for one side of a transition.
 * - clip: a real timeline clip
 * - black: a solid black background (used for IN/OUT edge transitions)
 * Never represent black as a fake Clip object — keep it explicit.
 */
export type TransitionSource =
  | { type: "clip"; clip: Clip }
  | { type: "black" };

/**
 * Compute the timeline interval [start, end) a transition occupies.
 *
 * - IN:  clip.from .. clip.from + duration
 * - OUT: clip.to - duration .. clip.to
 * - BETWEEN: centered/start/end around the cut point (outgoing.display.to)
 *
 * This is the single place that maps placement + alignment to a timeline
 * interval. Used by the overlap validation and (indirectly) the renderer.
 */
export function transitionIntervalMs(
  placement: TransitionPlacement,
  alignment: "center" | "start" | "end",
  durationMs: number,
  outgoing: Clip,
  incoming?: Clip | null,
): { start: number; end: number } {
  if (placement === "IN") {
    return { start: outgoing.display.from, end: outgoing.display.from + durationMs };
  }
  if (placement === "OUT") {
    return { start: outgoing.display.to - durationMs, end: outgoing.display.to };
  }
  // BETWEEN
  const cut = outgoing.display.to;
  if (alignment === "start") {
    return { start: cut, end: cut + durationMs };
  }
  if (alignment === "end") {
    return { start: cut - durationMs, end: cut };
  }
  const half = durationMs / 2;
  return { start: cut - half, end: cut + half };
}

/**
 * PREVIEW_FIX Phase 6 — visual-only video-transition targets.
 *
 * A video transition must only attach to visual clips (video/image — the
 * media-backed types the renderer composites). An audio clip selected while
 * the playhead sits over a video clip must never receive the transition.
 */
export function isVisualTransitionTarget(
  clip: Pick<Clip, "type"> | null | undefined,
): boolean {
  return !!clip && (clip.type === "video" || clip.type === "image");
}

/**
 * Prefer the explicitly selected clip when it is visual; otherwise fall back
 * to the visual clip at the playhead. Returns null when neither is visual —
 * callers must show "Select a video clip" instead of writing a transition.
 */
export function resolveVisualTransitionTarget<TClip extends Pick<Clip, "type">>(
  activeClip: TClip | null | undefined,
  playheadClip: TClip | null | undefined,
): TClip | null {
  if (activeClip && (activeClip.type === "video" || activeClip.type === "image")) return activeClip;
  if (playheadClip && (playheadClip.type === "video" || playheadClip.type === "image")) return playheadClip;
  return null;
}

// ─── Marker Types ───────────────────────────────────────────────────────────

export type MarkerColor = "color1" | "color2" | "color3" | "color4" | "color5" | "color6" | "color7" | "color8" | "color9" | "color10";

export interface TimelineMarker {
  id: string;
  timeMs: number;
  endTimeMs?: number;
  label: string;
  color: MarkerColor;
  type: "sequence" | "clip";
  clipId?: string;
  notes?: string;
}

export interface UIState {
  selection: string[];
  activeTrackId?: string;
  playheadTime: number;
  /** Whether the timeline is currently playing. Drives the live and cached video paths. */
  isPlaying: boolean;
  /** Playback rate multiplier (0.5, 1, 2, 4). */
  playbackRate: number;
  /** Optional Mark In (work-area start) in ms. When set with markOut, playback and export honor the range. */
  markIn: number | null;
  /** Optional Mark Out (work-area end) in ms. When set with markIn, playback and export honor the range. */
  markOut: number | null;
  zoom: number;
  scrollX: number;
  scrollY: number;
  timelineVisible: boolean;
  // ── Layout State ───────────────────────────────────────────────────────────
  activeMenuItem: string | null;
  showMenuItem: boolean;
  showControlItem: boolean;
  showToolboxItem: boolean;
  activeToolboxItem: string | null;
  floatingControl: string | null;
  drawerOpen: boolean;
  controItemDrawerOpen: boolean;
  typeControlItem: string;
  labelControlItem: string;
  // ── Crop State ──────────────────────────────────────────────────────────────
  cropTarget: string | null;
  cropArea: [number, number, number, number];
  cropSrc: string;
  cropElement: string | null;
  cropFileLoading: boolean;
  cropStep: number;
  cropScale: number;
  cropSize: { width: number; height: number };
  // ── Download State ───────────────────────────────────────────────────────────
  projectId: string;
  exporting: boolean;
  exportType: "json" | "mp4";
  exportProgress: number;
  exportOutput: { url: string; type: string; path?: string } | null;
  displayProgressModal: boolean;
  exportStage: string;
  exportDetail: string;
  exportElapsedMs: number;
  exportEstimatedMs: number;
  exportTotalFrames: number;
  exportCurrentFrame: number;
  // ── Folder State ───────────────────────────────────────────────────────────
  valueFolder: string;
  folderVideos: unknown[];
  // ── Tool State ───────────────────────────────────────────────────────────
  activeTool: "select" | "trackSelect" | "rippleEdit" | "razor" | "pen" | "rectangle" | "hand" | "text";
  // ── Scopes State ──────────────────────────────────────────────────────────
  showVideoScopes: boolean;
  // ── Workspace State ─────────────────────────────────────────────────────
  workspace: "edit" | "color" | "audio" | "agenting";
  // Rotoscope integration
  rotoscopePanelOpen: boolean;
  sendTextBehindRotoscopeSubject: boolean;
  rotoscopePanelPosition?: { x: number; y: number };
  // Audio Graph integration
  audioGraphPanelOpen: boolean;
  audioGraphPanelPosition?: { x: number; y: number };
  // Preview guide overlays (composition, aspect, safe zones, custom PNG)
  guides: PreviewGuideState;
}

export interface AppliedEffect {
  id: string;
  kind: string;
  params: Record<string, unknown>;
  enabled: boolean;
}

// ─── Mask Types ─────────────────────────────────────────────────────────────

export type MaskType = "oval" | "rectangle" | "custom";
export type MaskShape = "circle" | "ellipse" | "rect" | "polygon";

/**
 * How a mask folds into the coverage accumulated by earlier masks in the same
 * bag. Mirrors the Rust `CombineMode` (`ner-mask-intel`) exactly; `lighten`
 * (`max`) is the legacy Octavius union and the default, so projects written
 * before combine modes existed render identically.
 */
export type MaskCombineMode =
  | "none"
  | "add"
  | "subtract"
  | "intersect"
  | "lighten"
  | "darken"
  | "difference";

export const MASK_COMBINE_OPTIONS: { value: MaskCombineMode; label: string }[] = [
  { value: "none", label: "None" },
  { value: "add", label: "Add" },
  { value: "subtract", label: "Subtract" },
  { value: "intersect", label: "Intersect" },
  { value: "lighten", label: "Lighten" },
  { value: "darken", label: "Darken" },
  { value: "difference", label: "Difference" },
];

/** Normalize an unknown wire value to a combine mode (`lighten` fallback). */
export function normalizeMaskCombine(value: unknown): MaskCombineMode {
  switch (value) {
    case "none":
    case "add":
    case "subtract":
    case "intersect":
    case "lighten":
    case "darken":
    case "difference":
      return value;
    case "union":
    case "max":
      return "lighten";
    case "sub":
      return "subtract";
    case "min":
      return "darken";
    case "xor":
      return "difference";
    case "off":
      return "none";
    default:
      return "lighten";
  }
}

export interface MaskPoint {
  id?: string;
  x: number;
  y: number;
  /** Bezier handle going INTO this point (from the previous segment) */
  handleIn?: { x: number; y: number };
  /** Bezier handle going OUT of this point (towards the next segment) */
  handleOut?: { x: number; y: number };
}
