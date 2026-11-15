// Part 2 of the split module (mechanical; logic unchanged).
import type { EditorCommand, Clip, Track, Transform, AppliedEffect, TimelineMarker, KeyframeTrack, MediaAsset, ProjectFolder, UploadedFile, FontData, Transition, TransitionPlacement } from "../engine-core";
import {
  type LumetriColorParams,
  createLumetriColorParams,
  resetLumetriModule,
  clampLumetriParams,
} from "../lumetri-types";


/**
 * Update one or more params of an existing effect.
 */
export function updateEffectParams(
  clipId: string,
  effectId: string,
  params: Record<string, unknown>
): EditorCommand {
  return { type: "UPDATE_EFFECT", payload: { clipId, effectId, params } };
}

/**
 * Enable or disable an effect without removing it.
 */
export function toggleEffect(clipId: string, effectId: string, enabled: boolean): EditorCommand {
  return { type: "TOGGLE_EFFECT", payload: { clipId, effectId, enabled } };
}

/**
 * Add or update Lumetri color effect to a clip with full nested params.
 */
export function setLumetriParams(
  clipId: string,
  effectId: string,
  params: Partial<LumetriColorParams>
): EditorCommand {
  return {
    type: "UPDATE_EFFECT",
    payload: { clipId, effectId, params },
  };
}

/**
 * Reset a specific module within Lumetri effect.
 */
export function resetLumetriModuleCommand(
  clipId: string,
  effectId: string,
  module: keyof LumetriColorParams
): EditorCommand {
  const defaultParams = createLumetriColorParams();
  const moduleDefault = defaultParams[module];
  return {
    type: "UPDATE_EFFECT",
    payload: {
      clipId,
      effectId,
      params: { [module]: moduleDefault },
    },
  };
}

/**
 * Reset the entire Lumetri effect to defaults.
 */
export function resetLumetriEffect(
  clipId: string,
  effectId: string
): EditorCommand {
  const defaultParams = createLumetriColorParams() as unknown as Record<string, unknown>;
  return {
    type: "UPDATE_EFFECT",
    payload: { clipId, effectId, params: defaultParams },
  };
}

/**
 * Update a nested path in Lumetri params.
 * Path format: "module.subModule.property" e.g., "basicCorrection.whiteBalance.temperature"
 */
export function updateLumetriPath(
  clipId: string,
  effectId: string,
  path: string,
  value: unknown
): EditorCommand {
  // Build nested object from path
  const keys = path.split(".");
  const nested: Record<string, unknown> = {};
  let current: Record<string, unknown> = nested;

  for (let i = 0; i < keys.length - 1; i++) {
    current[keys[i]] = {};
    current = current[keys[i]] as Record<string, unknown>;
  }
  current[keys[keys.length - 1]] = value;

  return {
    type: "UPDATE_EFFECT",
    payload: { clipId, effectId, params: nested },
  };
}

// ─── Selection ───────────────────────────────────────────────────────────────

export function setSelection(clipIds: string[]): EditorCommand {
  return { type: "SET_SELECTION", payload: { clipIds } };
}

export function selectClip(clipId: string): EditorCommand {
  return setSelection([clipId]);
}

export function clearSelection(): EditorCommand {
  return setSelection([]);
}

// ─── Playhead ────────────────────────────────────────────────────────────────

export function setPlayhead(timeMs: number): EditorCommand {
  return { type: "SET_PLAYHEAD", payload: { timeMs: Math.max(0, timeMs) } };
}

// Player frame sync
// Phase 4: `seekPlayer` / `registerPlayerSeek` are gone. The Remotion player
// was the only registrant, and it never registered — every remaining call site
// was dispatching a seek into a null function. Playback seeking now goes
// through the native transport driver (see player/native-transport-driver).

// ─── Zoom / scroll ────────────────────────────────────────────────────────────

export function setZoom(zoom: number): EditorCommand {
  return { type: "SET_ZOOM", payload: { zoom } };
}

export function setScroll(scrollX?: number, scrollY?: number): EditorCommand {
  return { type: "SET_SCROLL", payload: { scrollX, scrollY } };
}

// ─── Track commands ───────────────────────────────────────────────────────────

export function addTrack(track: Track): EditorCommand {
  return { type: "ADD_TRACK", payload: { track } };
}

export function removeTrack(trackId: string): EditorCommand {
  return { type: "REMOVE_TRACK", payload: { trackId } };
}

export function updateTrack(
  trackId: string,
  patch: { locked?: boolean; muted?: boolean; hidden?: boolean; name?: string; order?: number; pairedTrackId?: string; solo?: boolean }
): EditorCommand {
  return { type: "UPDATE_TRACK", payload: { trackId, ...patch } };
}

/**
 * Replace ONE track's entire insert chain (the "Core Console" slots and the
 * track rack) with `effects`. Ordered — the array IS the processing order.
 * Replace-array semantics (never merged): pass `[]` to clear the chain.
 * Callers batch with beginBatch/endBatch for one undo entry per gesture.
 */
export function setTrackEffects(trackId: string, effects: AppliedEffect[]): EditorCommand {
  return { type: "SET_TRACK_EFFECTS", payload: { trackId, effects } };
}

// ─── Canvas commands ──────────────────────────────────────────────────────────

export function setCanvas(width: number, height: number): EditorCommand {
  return { type: "SET_CANVAS", payload: { width, height } };
}

export function setFps(fps: number): EditorCommand {
  return { type: "SET_FPS", payload: { fps: Math.max(1, Math.min(120, fps)) } };
}

// ─── History commands ─────────────────────────────────────────────────────────

export function undo(): EditorCommand {
  return { type: "UNDO" };
}

export function redo(): EditorCommand {
  return { type: "REDO" };
}

// ─── Split clip ──────────────────────────────────────────────────────────────

export function splitClip(clipId: string, splitTimeMs: number): EditorCommand {
  return { type: "SPLIT_CLIP", payload: { clipId, splitTimeMs } };
}

// ─── Clone clip ──────────────────────────────────────────────────────────────

export function cloneClip(clipId: string): EditorCommand {
  return { type: "CLONE_CLIP", payload: { clipId } };
}

// ─── Lane-aware track insertion ─────────────────────────────────────────────────

export function insertTrackAbove(sourceTrackId: string): EditorCommand {
  return { type: "INSERT_TRACK_ABOVE", payload: { sourceTrackId } };
}

export function insertTrackBelow(sourceTrackId: string): EditorCommand {
  return { type: "INSERT_TRACK_BELOW", payload: { sourceTrackId } };
}

// --- Rotoscope panel toggles ---

/** Open or close the floating rotoscope panel. Persists across selections. */
export function setRotoscopePanelOpen(open: boolean): EditorCommand {
  return { type: "SET_ROTOSCOPE_PANEL_OPEN", payload: { open } };
}

/** Persist the drag-handle position of the rotoscope panel. */
export function setRotoscopePanelPosition(x: number, y: number): EditorCommand {
  return { type: "SET_ROTOSCOPE_PANEL_POSITION", payload: { x, y } };
}

/**
 * "Send new text behind rotoscoped subject" toggle. Lives on the engine
 * state, not local component state, so it survives panel close/reopen.
 */
export function setTextBehindRotoscopeSubject(enabled: boolean): EditorCommand {
  return { type: "SET_TEXT_BEHIND_ROTOSCOPE", payload: { enabled } };
}

/** Stamp rotoscope provenance on a clip after apply. */
export function setClipRotoscopeFlags(
  clipId: string,
  patch: {
    isRotoscopeSubject?: boolean;
    rotoscopeSourceTrackId?: string | null;
    rotoscopeMatteSetId?: string | null;
    rotoscopeMatteVersion?: number | null;
    rotoscopeMatteQuality?: "clean" | "incomplete" | null;
  },
): EditorCommand {
  return { type: "SET_CLIP_ROTOSCOPE_FLAGS", payload: { clipId, ...patch } };
}
