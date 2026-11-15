// Part 3 of the split module (mechanical; logic unchanged).
import type { EditorCommand, Clip, Track, Transform, AppliedEffect, TimelineMarker, KeyframeTrack, MediaAsset, ProjectFolder, UploadedFile, FontData, Transition, TransitionPlacement } from "../engine-core";
import { nanoid } from "../engine-core";
import type { TransitionParams } from "../../transitions/params";


// --- Audio Graph panel toggle ---

/** Open or close the floating Audio Graph panel. Persists across selections. */
export function setAudioGraphPanelOpen(open: boolean): EditorCommand {
  return { type: "SET_AUDIO_GRAPH_PANEL_OPEN", payload: { open } };
}

/** Persist the drag-handle position of the Audio Graph panel. */
export function setAudioGraphPanelPosition(x: number, y: number): EditorCommand {
  return { type: "SET_AUDIO_GRAPH_PANEL_POSITION", payload: { x, y } };
}

export function cloneClipToNewLane(clipId: string, position: "above" | "below"): EditorCommand {
  return { type: "CLONE_CLIP_TO_NEW_LANE", payload: { clipId, position } };
}

// ─── Clip label ─────────────────────────────────────────────────────────────

export function setClipLabel(clipId: string, label: string | undefined): EditorCommand {
  return { type: "SET_CLIP_LABEL", payload: { clipId, label } };
}

// ─── Link/Unlink clip groups ─────────────────────────────────────────────────

export function linkClips(clipIds: string[]): EditorCommand {
  return { type: "LINK_CLIPS", payload: { clipIds } };
}

export function unlinkClips(clipIds: string[]): EditorCommand {
  return { type: "UNLINK_CLIPS", payload: { clipIds } };
}

// ─── Merge/Unmerge compound clips ───────────────────────────────────────────

export function mergeClips(clipIds: string[]): EditorCommand {
  return { type: "MERGE_CLIPS", payload: { clipIds } };
}

export function unmergeClip(clipId: string): EditorCommand {
  return { type: "UNMERGE_CLIP", payload: { clipId } };
}

// ─── Transitions ──────────────────────────────────────────────────────────────

/**
 * Apply a transition between two adjacent clips on the same track.
 * - Creates a first-class Transition object in state.transitions
 * - Overlaps clip display ranges based on alignment
 * - incomingClipId can be null for edge transitions (fade in/out)
 *
 * THE TRANSITION ID IS MINTED HERE, NOT IN THE REDUCER.
 *
 * The id has to be the SAME in the TS store and in the native store, or a
 * later REMOVE_TRANSITION cannot find it. When the reducer minted it, the
 * native reducer minted a DIFFERENT one (`uuid::Uuid::new_v4()`), so the
 * removal was declined, the transition survived natively, and the facade's
 * decline reconcile brought it back in the UI.
 *
 * Minting it at the command boundary puts one id on the wire, and both
 * reducers adopt it.
 */
export function applyTransition(
  outgoingClipId: string,
  incomingClipId: string | null,
  kind: string,
  durationMs: number,
  params: TransitionParams = {},
  options?: {
    alignment?: "center" | "start" | "end";
    easing?: Transition["easing"];
    reverse?: boolean;
    placement?: TransitionPlacement;
    /** Pre-minted id (the caller owns it). One is minted when omitted. */
    transitionId?: string;
  }
): EditorCommand {
  return {
    type: "APPLY_TRANSITION",
    payload: {
      outgoingClipId,
      incomingClipId,
      kind,
      durationMs,
      transitionId: options?.transitionId ?? nanoid(),
      alignment: options?.alignment,
      easing: options?.easing,
      params,
      reverse: options?.reverse,
      placement: options?.placement,
    },
  };
}

/**
 * Remove a transition by its ID.
 * Un-overlaps the clips and deletes the transition object.
 */
export function removeTransition(transitionId: string): EditorCommand {
  return { type: "REMOVE_TRANSITION", payload: { transitionId } };
}

/**
 * Update a transition's properties (duration, alignment, easing, params, reverse).
 * Re-computes clip overlaps if duration or alignment changed.
 */
export function updateTransition(
  transitionId: string,
  changes: Partial<Pick<Transition, "durationMs" | "alignment" | "easing" | "params" | "reverse">>
): EditorCommand {
  return { type: "UPDATE_TRANSITION", payload: { transitionId, changes } };
}

// ─── Clear all ──────────────────────────────────────────────────────────────

export function clearAll(): EditorCommand {
  return { type: "CLEAR_ALL", payload: undefined };
}

// ─── Layout State Commands ───────────────────────────────────────────────────

export function setLayout(payload: {
  activeMenuItem?: string | null;
  showMenuItem?: boolean;
  showControlItem?: boolean;
  showToolboxItem?: boolean;
  activeToolboxItem?: string | null;
  floatingControl?: string | null;
  drawerOpen?: boolean;
  controItemDrawerOpen?: boolean;
  typeControlItem?: string;
  labelControlItem?: string;
  showVideoScopes?: boolean;
}): EditorCommand {
  return { type: "SET_LAYOUT", payload };
}

export function setActiveMenuItem(menuItem: string | null): EditorCommand {
  return { type: "SET_LAYOUT", payload: { activeMenuItem: menuItem } };
}

export function setShowMenuItem(show: boolean): EditorCommand {
  return { type: "SET_LAYOUT", payload: { showMenuItem: show } };
}

export function setShowControlItem(show: boolean): EditorCommand {
  return { type: "SET_LAYOUT", payload: { showControlItem: show } };
}

export function setFloatingControl(control: string | null): EditorCommand {
  return { type: "SET_LAYOUT", payload: { floatingControl: control } };
}

export function setDrawerOpen(open: boolean): EditorCommand {
  return { type: "SET_LAYOUT", payload: { drawerOpen: open } };
}

export function setShowVideoScopes(show: boolean): EditorCommand {
  return { type: "SET_LAYOUT", payload: { showVideoScopes: show } };
}

export function setWorkspace(ws: "edit" | "color" | "audio" | "agenting"): EditorCommand {
  return { type: "SET_LAYOUT", payload: { workspace: ws } };
}

// ── Preview Guides (UI-only, never in export) ───────────────────────────────

export function setGuides(payload: Extract<EditorCommand, { type: "SET_GUIDES" }>["payload"]): EditorCommand {
  return { type: "SET_GUIDES", payload };
}

export function setGlobalGrading(payload: {
  enabled?: boolean;
  params?: Record<string, unknown>;
}): EditorCommand {
  return { type: "SET_GLOBAL_GRADING", payload };
}

/**
 * Master session gain — persisted project property (1 = unity). The native
 * session also applies it live (`octavius_audio_session_set_volume`); this
 * command is the persisted half so save/reopen and export match playback.
 */
export function setProjectMasterVolume(volume: number): EditorCommand {
  return { type: "SET_PROJECT_MASTER_VOLUME", payload: { volume } };
}

// ─── Crop State Commands ────────────────────────────────────────────────────

export function setCropTarget(target: string | null): EditorCommand {
  return { type: "SET_CROP_TARGET", payload: { target } };
}

export function setCropArea(area: [number, number, number, number]): EditorCommand {
  return { type: "SET_CROP_AREA", payload: { area } };
}

export function setCropSrc(src: string): EditorCommand {
  return { type: "SET_CROP_SRC", payload: { src } };
}

export function setCropElement(element: string | null): EditorCommand {
  return { type: "SET_CROP_ELEMENT", payload: { element } };
}

export function setCropState(payload: {
  fileLoading?: boolean;
  step?: number;
  scale?: number;
  size?: { width: number; height: number };
}): EditorCommand {
  return { type: "SET_CROP_STATE", payload };
}

export function clearCrop(): EditorCommand {
  return { type: "CLEAR_CROP", payload: undefined };
}

// ─── Download State Commands ───────────────────────────────────────────────

export function setExportState(payload: {
  projectId?: string;
  exporting?: boolean;
  exportType?: "json" | "mp4";
  exportProgress?: number;
  exportOutput?: { url: string; type: string; path?: string } | null;
  displayProgressModal?: boolean;
  exportStage?: string;
  exportDetail?: string;
  exportElapsedMs?: number;
  exportEstimatedMs?: number;
  exportTotalFrames?: number;
  exportCurrentFrame?: number;
}): EditorCommand {
  return { type: "SET_EXPORT_STATE", payload };
}

// ─── Folder State Commands ─────────────────────────────────────────────────

export function setFolderState(payload: {
  valueFolder?: string;
  folderVideos?: unknown[];
}): EditorCommand {
  return { type: "SET_FOLDER_STATE", payload };
}

// ─── Tool selection ───────────────────────────────────────────────────────────

export type EditorTool = "select" | "trackSelect" | "rippleEdit" | "razor" | "pen" | "rectangle" | "hand" | "text";

export function setTool(tool: EditorTool): EditorCommand {
  return { type: "SET_TOOL", payload: { tool } };
}

// ─── Upload/Files Commands ────────────────────────────────────────────────

export function addUpload(upload: UploadedFile): EditorCommand {
  return { type: "ADD_UPLOAD", payload: { upload } };
}

export function updateUpload(id: string, patch: Partial<UploadedFile>): EditorCommand {
  return { type: "UPDATE_UPLOAD", payload: { id, patch } };
}

export function removeUpload(id: string): EditorCommand {
  return { type: "REMOVE_UPLOAD", payload: { id } };
}

export function clearUploads(): EditorCommand {
  return { type: "CLEAR_UPLOADS", payload: undefined };
}

export function addFolder(folder: ProjectFolder): EditorCommand {
  return { type: "ADD_FOLDER", payload: { folder } };
}

export function removeFolder(id: string): EditorCommand {
  return { type: "REMOVE_FOLDER", payload: { id } };
}

export function renameFolder(id: string, name: string): EditorCommand {
  return { type: "RENAME_FOLDER", payload: { id, name } };
}

export function moveFileToFolder(fileId: string, folderId: string | null): EditorCommand {
  return { type: "MOVE_FILE_TO_FOLDER", payload: { fileId, folderId } };
}

export function addMediaAsset(asset: MediaAsset): EditorCommand {
  return { type: "ADD_MEDIA_ASSET", payload: { asset } };
}

export function setUploadModal(show: boolean): EditorCommand {
  return { type: "SET_UPLOAD_MODAL", payload: { show } };
}

// ─── Font State Commands ───────────────────────────────────────────────────

export function setFonts(fonts: FontData[]): EditorCommand {
  return { type: "SET_FONTS", payload: { fonts } };
}

// ─── Keyframe State Commands ────────────────────────────────────────────────

export function setKeyframeTrack(
  clipId: string,
  property: string,
  track: KeyframeTrack
): EditorCommand {
  return { type: "SET_KEYFRAME_TRACK", payload: { clipId, property, track } };
}

export function removeKeyframeTrack(clipId: string, property: string): EditorCommand {
  return { type: "REMOVE_KEYFRAME_TRACK", payload: { clipId, property } };
}

/**
 * Write several channels of one clip in a single dispatch. Use this whenever a
 * gesture produces a set of tracks that only make sense together (mask path
 * tracking's six affine channels): applied one-by-one they cost one undo entry
 * each, and a single undo then leaves the evaluator sampling a half-rewound
 * affine.
 */
export function setKeyframeTracks(
  clipId: string,
  tracks: Record<string, KeyframeTrack>
): EditorCommand {
  return { type: "SET_KEYFRAME_TRACKS", payload: { clipId, tracks } };
}

export function removeKeyframeTracks(
  clipId: string,
  properties: string[]
): EditorCommand {
  return { type: "REMOVE_KEYFRAME_TRACKS", payload: { clipId, properties } };
}

export function clearKeyframesForClip(clipId: string): EditorCommand {
  return { type: "CLEAR_KEYFRAMES_FOR_CLIP", payload: { clipId } };
}

// ─── Runtime Refs Commands ─────────────────────────────────────────────────
// Phase 3: SET_PLAYER_REF is gone with the Remotion player — the native
// playback clock owns the playhead, so there is no player instance to store.
// SET_SCENE_MOVEABLE_REF stays: the drag/gesture controller is UI chrome,
// not preview rendering.

export function setSceneMoveableRef(ref: unknown): EditorCommand {
  return { type: "SET_SCENE_MOVEABLE_REF", payload: { ref } };
}

export function setBackground(background: { type: "color" | "image"; value: string }): EditorCommand {
  return { type: "SET_BACKGROUND", payload: { background } };
}

export function setViewTimeline(visible: boolean): EditorCommand {
  return { type: "SET_VIEW_TIMELINE", payload: { visible } };
}

// ─── Marker Commands ───────────────────────────────────────────────────────

export function addMarker(marker: TimelineMarker): EditorCommand {
  return { type: "ADD_MARKER", payload: { marker } };
}

export function removeMarker(id: string): EditorCommand {
  return { type: "REMOVE_MARKER", payload: { id } };
}

export function updateMarker(id: string, updates: Partial<TimelineMarker>): EditorCommand {
  return { type: "UPDATE_MARKER", payload: { id, updates } };
}

export function moveMarker(id: string, timeMs: number): EditorCommand {
  return { type: "MOVE_MARKER", payload: { id, timeMs } };
}

export function clearMarkers(): EditorCommand {
  return { type: "CLEAR_MARKERS", payload: undefined };
}

// --- Playback control ------------------------------------------------------
// Drives both the live Remotion player and the cached <video> element. The
// player.tsx component subscribes to ui.isPlaying and ui.playbackRate and
// applies them imperatively to whichever player path is active.
export function setPlaying(playing: boolean): EditorCommand {
  return { type: "SET_PLAYING", payload: { playing } };
}

/** Set the Mark In (work-area start) to a specific time, or null to clear. */
export function setMarkIn(timeMs: number | null): EditorCommand {
  return { type: "SET_MARK_IN", payload: { timeMs } };
}

/** Set the Mark Out (work-area end) to a specific time, or null to clear. */
export function setMarkOut(timeMs: number | null): EditorCommand {
  return { type: "SET_MARK_OUT", payload: { timeMs } };
}

/** Clear both Mark In and Mark Out. */
export function clearMarks(): EditorCommand {
  return { type: "CLEAR_MARKS", payload: {} };
}

export function setTimelinePlaybackRate(rate: number): EditorCommand {
  return { type: "SET_PLAYBACK_RATE", payload: { rate } };
}

export function resolveOverwrite(clipIds: string[]): EditorCommand {
  return { type: "RESOLVE_OVERWRITE", payload: { clipIds } };
}

export function rippleDelete(
  regions: { from: number; to: number }[],
  scope: { mode: "all-unlocked" } | { mode: "selected-tracks"; trackIds: string[] },
  opts?: { preserveLinkedSync?: boolean }
): EditorCommand {
  return {
    type: "RIPPLE_DELETE",
    payload: { regions, scope, preserveLinkedSync: opts?.preserveLinkedSync ?? true },
  };
}