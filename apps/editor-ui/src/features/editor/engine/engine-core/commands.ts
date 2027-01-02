import type {
  Project, Track, Clip, Sequence, Transition, Transform, AppliedEffect, Mask, ClipMasks,
  TimelineMarker, SourceMarker, SourceReview, UIState, UploadedFile, MediaAsset, FontData, GlobalGradingState,
  CustomMaskSegment, KeyframeTrack, ProjectFolder, TransitionPlacement
} from "./types";
import type { MediaProbeResult, DecodeStrategy, PersistStatus } from "../../media/types";
import type { PreviewGuideState } from "../../scene/guides/types";
import type { TransitionParams } from "../../transitions/params";

export type NativeTextWordTarget = {
  expectedText: string;
  expectedWords: string[];
  indices: number[];
};

export type NativeTextEdit =
  | { kind: "fontFace"; faceId: string }
  | { kind: "animation"; animationId: string | null }
  | { kind: "captionTemplate"; templateId: string }
  | { kind: "textPreset"; presetIndex: number }
  | { kind: "quickStyle"; presetId: string }
  | { kind: "properties"; patch: Record<string, unknown>; target?: NativeTextWordTarget | null }
  | { kind: "wordRole"; expectedText: string; expectedWords: string[]; indices: number[]; role: "power" | "keyword"; enabled: boolean }
  | { kind: "layout"; patch: Record<string, unknown> }
  | { kind: "uniformScale"; percent: number };

export type EditorCommand =
  | { type: "EDIT_TEXT"; payload: { clipId: string; edit: NativeTextEdit } }
  | { type: "REGROUP_CAPTIONS"; payload: { clipIds: string[]; mode: "linesPerCaption" | "punctuationOrPause" | "time" | "singleWord"; linesPerCaption?: number; wordWidths?: number[]; spaceWidth?: number; maxWidth?: number } }
  | { type: "MOVE_LINKED_CLIPS"; payload: { clipId: string; newStart: number; newTrackId?: string } }
  | { type: "CLOSE_GAPS" }
  | { type: "ADD_EDIT_ALL"; payload: { timeMs: number } }
  | { type: "MAKE_SUBCLIP"; payload: { clipId: string; fromMs: number; toMs: number; name: string } }
  | { type: "EXTRACT_AUDIO"; payload: { clipId: string } }
  | { type: "PASTE_INSERT"; payload: { playheadMs?: number } }
  | { type: "SET_SPEED_RAMP"; payload: { clipId: string; mode: "steps" | "smooth"; segments: { fromMs: number; toMs: number; ratePercent: number }[] } }
  | { type: "DUCK_AUDIO"; payload: { musicTrackId: string; voiceTrackId: string; volumePercent: number; padMs: number; rampMs: number } }
  | { type: "EDIT_KEYFRAME"; payload: { clipId: string; property: string; keyframeId?: string; timeMs?: number; patch: Record<string, unknown>; defaultValue?: number } }
  | { type: "PASTE_KEYFRAME_TRACK"; payload: { clipId: string; property: string; source: KeyframeTrack; offsetMs: number } }
  | { type: "KEYFRAME_REMOVE"; payload: { clipId: string; property: string; keyframeId: string } }
  | { type: "FIT_CLIP_TO_CANVAS"; payload: { clipId: string; mode: "scale" | "fit" | "fill" } }
  | { type: "AUTO_CUT_SILENCE"; payload: { clipId: string; regions: { from: number; to: number }[] } }
  | { type: "APPLY_CLIP_ATTRIBUTES"; payload: { clipIds: string[]; source: Record<string, unknown>; flags: Record<string, boolean>; remove: boolean } }
  | { type: "SET_CLIP_SPEED"; payload: { clipIds: string[]; speed: number } }
  // Native semantic edits.
  | { type: "SOURCE_INSERT"; payload: { clips: Clip[]; atMs: number } }
  | { type: "SOURCE_OVERWRITE"; payload: { clips: Clip[] } }
  // Track commands
  | { type: "ADD_TRACK";    payload: { track: Track } }
  | { type: "REMOVE_TRACK"; payload: { trackId: string } }
  | { type: "UPDATE_TRACK"; payload: { trackId: string; locked?: boolean; muted?: boolean; hidden?: boolean; name?: string; order?: number; pairedTrackId?: string; solo?: boolean } }
  | { type: "SET_TRACK_EFFECTS"; payload: { trackId: string; effects: AppliedEffect[] } }
  | { type: "INSERT_TRACK_ABOVE"; payload: { sourceTrackId: string } }
  | { type: "INSERT_TRACK_BELOW"; payload: { sourceTrackId: string } }
  | { type: "CLONE_CLIP_TO_NEW_LANE"; payload: { clipId: string; position: "above" | "below" } }

  // Clip CRUD
  | { type: "ADD_CLIP";    payload: { clip: Clip; trackId?: string } }
  | { type: "DELETE_CLIP"; payload: { clipIds: string[] } }
  | { type: "MOVE_CLIP";   payload: { clipId: string; newStart: number; newTrackId?: string } }
  | { type: "CLEAR_ALL";  payload?: undefined }

  // Split and clone
  | { type: "SPLIT_CLIP"; payload: { clipId: string; splitTimeMs: number; temporaryIds?: { left: string; right: string } } }
  | { type: "CLONE_CLIP"; payload: { clipId: string } }

  // Link/Unlink groups
  | { type: "LINK_CLIPS"; payload: { clipIds: string[] } }
  | { type: "UNLINK_CLIPS"; payload: { clipIds: string[] } }

  // Merge/Unmerge compound clips
  | { type: "MERGE_CLIPS"; payload: { clipIds: string[] } }
  | { type: "UNMERGE_CLIP"; payload: { clipId: string } }

  // Clip property updates — plain deep merge, no markers
  | {
      type: "UPDATE_CLIP";
      payload: {
        clipId: string;
        details?: Record<string, unknown>;
        transform?: Partial<Transform>;
        display?: { from?: number; to?: number };
        trim?: { from?: number; to?: number };
        name?: string;
        appliedEffects?: AppliedEffect[];
        keyframeIds?: string[];
        /** Repoint the clip at another registered asset (e.g. Audio Lab bake). */
        assetId?: string;
      };
    }

  // Explicit trim command (timeline drag handles)
  | { type: "TRIM_CLIP"; payload: { clipId: string; display: { from: number; to: number }; trim?: { from: number; to: number } } }

  // Edge-trim command — non-destructive source recovery + ripple.
  // `newTrim` is the desired source in/out after the drag (already shifted on
  // the dragged edge). The reducer clamps to the soft or hard bound, recomputes
  // display, applies linked-AV sync, and (when ripple) shifts all downstream
  // clips across every track. Transitions touching the clip are shrunk to fit
  // the new available handles (never grown).
  | { type: "TRIM_CLIP_EDGE"; payload: {
      clipId: string;
      edge: "left" | "right";
      newTrim: { from: number; to: number };
      ripple: boolean;
      recovery?: "soft" | "full";
    } }

  // Explicit effect commands
  | { type: "APPLY_EFFECT";  payload: { clipId: string; effect: AppliedEffect } }
  | { type: "REMOVE_EFFECT"; payload: { clipId: string; effectId: string } }
  | { type: "UPDATE_EFFECT"; payload: { clipId: string; effectId: string; params: Record<string, unknown> } }
  | { type: "UPDATE_EFFECT_AT"; payload: { clipId: string; effectId: string; params: Record<string, unknown>; keyframes: Array<{ clipId: string; property: string; timeMs: number; value: number | string | boolean }> } }
  | { type: "TOGGLE_EFFECT"; payload: { clipId: string; effectId: string; enabled: boolean } }
  | { type: "MOVE_EFFECT"; payload: { clipId: string; effectId: string; beforeEffectId: string | null } }
  | { type: "SET_CLIP_TEXT"; payload: { clipId: string; text: string } }
  | { type: "SET_ADJUSTMENT"; payload: { clipId: string; key: string; value: number } }

  // Transition commands
  | { type: "APPLY_TRANSITION"; payload: { outgoingClipId: string; incomingClipId: string | null; kind: string; durationMs: number; transitionId?: string; alignment?: "center" | "start" | "end"; easing?: Transition["easing"]; params?: TransitionParams; reverse?: boolean; placement?: TransitionPlacement } }
  | { type: "REMOVE_TRANSITION"; payload: { transitionId: string } }
  | { type: "UPDATE_TRANSITION"; payload: { transitionId: string; changes: Partial<Pick<Transition, "durationMs" | "alignment" | "easing" | "params" | "reverse">> } }

  // UI state
  | { type: "SET_SELECTION"; payload: { clipIds: string[] } }
  | { type: "SET_PLAYHEAD";  payload: { timeMs: number } }
  | { type: "SET_PLAYING"; payload: { playing: boolean } }
  | { type: "SET_PLAYBACK_RATE"; payload: { rate: number } }
  | { type: "SET_MARK_IN"; payload: { timeMs: number | null } }
  | { type: "SET_MARK_OUT"; payload: { timeMs: number | null } }
  | { type: "CLEAR_MARKS"; payload: Record<string, never> }
  | { type: "SET_ZOOM";      payload: { zoom: number } }
  | { type: "SET_SCROLL";    payload: { scrollX?: number; scrollY?: number } }

  // Canvas
  | { type: "SET_CANVAS"; payload: { width: number; height: number } }
  | { type: "SET_FPS"; payload: { fps: number } }
  | {
      type: "SET_SEQUENCE_SETTINGS";
      payload: {
        width: number;
        height: number;
        fpsNum: number;
        fpsDen: number;
        parNum: number;
        parDen: number;
      };
    }
  | { type: "SET_PROJECT_NAME"; payload: { name: string } }

  // History
  | { type: "UNDO" }
  | { type: "REDO" }

  // Clip label
  | { type: "SET_CLIP_LABEL"; payload: { clipId: string; label: string | undefined } }

  // Bulk load

  // ── Layout State Commands ─────────────────────────────────────────────────
  | { type: "SET_LAYOUT"; payload: {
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
      workspace?: "edit" | "color" | "audio" | "agenting";
    }}

  // ── Global Grading Commands ─────────────────────────────────────────────
  | { type: "SET_GLOBAL_GRADING"; payload: {
      enabled?: boolean;
      params?: Record<string, unknown>;
    }}
  | { type: "SET_PROJECT_MASTER_VOLUME"; payload: { volume: number } }
  // ─── Rotoscope Commands ────────────────────────────────────────────────────────
  | { type: "SET_ROTOSCOPE_PANEL_OPEN"; payload: { open: boolean } }
  | { type: "SET_ROTOSCOPE_PANEL_POSITION"; payload: { x: number; y: number } }
  | { type: "SET_TEXT_BEHIND_ROTOSCOPE"; payload: { enabled: boolean } }
  | { type: "SET_CLIP_ROTOSCOPE_FLAGS"; payload: { clipId: string; isRotoscopeSubject?: boolean; rotoscopeSourceTrackId?: string | null; rotoscopeMatteSetId?: string | null; rotoscopeMatteVersion?: number | null; rotoscopeMatteQuality?: "clean" | "incomplete" | null } }
  | { type: "SET_AUDIO_GRAPH_PANEL_OPEN"; payload: { open: boolean } }
  | { type: "SET_AUDIO_GRAPH_PANEL_POSITION"; payload: { x: number; y: number } }

  // ── Crop State Commands ────────────────────────────────────────────────────
  | { type: "SET_CROP_TARGET"; payload: { target: string | null } }
  | { type: "SET_CROP_AREA"; payload: { area: [number, number, number, number] } }
  | { type: "SET_CROP_SRC"; payload: { src: string } }
  | { type: "SET_CROP_ELEMENT"; payload: { element: string | null } }
  | { type: "SET_CROP_STATE"; payload: {
      fileLoading?: boolean;
      step?: number;
      scale?: number;
      size?: { width: number; height: number };
    }}
  | { type: "CLEAR_CROP"; payload?: undefined }

  // ── Download State Commands ───────────────────────────────────────────────
  | { type: "SET_EXPORT_STATE"; payload: {
      projectId?: string;
      exporting?: boolean;
      exportType?: "json" | "mp4";
      exportProgress?: number;
      exportOutput?: { url: string; type: string; path?: string; jobId?: string } | null;
      displayProgressModal?: boolean;
      exportStage?: string;
      exportDetail?: string;
      exportElapsedMs?: number;
      exportEstimatedMs?: number;
      exportTotalFrames?: number;
      exportCurrentFrame?: number;
    }}

  // ── Folder State Commands ─────────────────────────────────────────────────
  | { type: "SET_FOLDER_STATE"; payload: {
      valueFolder?: string;
      folderVideos?: unknown[];
    }}

  // ── Tool Commands ─────────────────────────────────────────────────────────
  | { type: "SET_TOOL"; payload: { tool: "select" | "trackSelect" | "rippleEdit" | "razor" | "pen" | "rectangle" | "hand" | "text" } }

  // ── Upload/Files Commands ────────────────────────────────────────────────
  | { type: "ADD_UPLOAD"; payload: { upload: UploadedFile } }
  | { type: "UPDATE_UPLOAD"; payload: { id: string; patch: Partial<UploadedFile> } }
  | { type: "REMOVE_UPLOAD"; payload: { id: string } }
  | { type: "CLEAR_UPLOADS"; payload?: undefined }
  | { type: "ADD_FOLDER"; payload: { folder: ProjectFolder } }
  | { type: "REMOVE_FOLDER"; payload: { id: string } }
  | { type: "RENAME_FOLDER"; payload: { id: string; name: string } }
  | { type: "MOVE_FILE_TO_FOLDER"; payload: { fileId: string; folderId: string | null } }
  | { type: "ADD_MEDIA_ASSET"; payload: { asset: MediaAsset } }
  | { type: "UPDATE_MEDIA_ASSET_SOURCE_REVIEW"; payload: { assetId: string; sourceReview?: SourceReview } }
  | { type: "SET_UPLOAD_MODAL"; payload: { show: boolean } }

  // ── Data State (Fonts) Commands ───────────────────────────────────────────
  | { type: "SET_FONTS"; payload: { fonts: FontData[] } }

  // ── Keyframe State Commands ───────────────────────────────────────────────
  | { type: "SET_KEYFRAME_TRACK"; payload: { clipId: string; property: string; track: KeyframeTrack } }
  | { type: "REMOVE_KEYFRAME_TRACK"; payload: { clipId: string; property: string } }
  // Atomic multi-channel write: one dispatch, one undo entry. Mask path
  // tracking produces the six affine channels as a set — writing them one at a
  // time costs six history entries, so a single undo leaves a half-rewound
  // affine. Mirrors Rust `EditorCommand::SetKeyframeTracks`.
  | { type: "SET_KEYFRAME_TRACKS"; payload: { clipId: string; tracks: Record<string, KeyframeTrack> } }
  | { type: "REMOVE_KEYFRAME_TRACKS"; payload: { clipId: string; properties: string[] } }
  | { type: "CLEAR_KEYFRAMES_FOR_CLIP"; payload: { clipId: string } }

  // ── Runtime Refs Commands ────────────────────────────────────────────────
  // Phase 3: SET_PLAYER_REF removed with the Remotion player.
  | { type: "SET_SCENE_MOVEABLE_REF"; payload: { ref: unknown } }
  | { type: "SET_BACKGROUND"; payload: { background: { type: "color" | "image"; value: string } } }
  | { type: "SET_VIEW_TIMELINE"; payload: { visible: boolean } }

  // ── Marker Commands ─────────────────────────────────────────────────────────
  | { type: "ADD_MARKER"; payload: { marker: TimelineMarker } }
  | { type: "REMOVE_MARKER"; payload: { id: string } }
  | { type: "UPDATE_MARKER"; payload: { id: string; updates: Partial<TimelineMarker> } }
  | { type: "MOVE_MARKER"; payload: { id: string; timeMs: number } }
  | { type: "CLEAR_MARKERS"; payload?: undefined }
  | { type: "ADD_SOURCE_MARKER"; payload: { marker: SourceMarker } }
  | { type: "UPDATE_SOURCE_MARKER"; payload: { id: string; updates: Partial<SourceMarker> } }
  | { type: "REMOVE_SOURCE_MARKER"; payload: { id: string } }

  // ── Preview Cache Commands ───────────────────────────────────────────────
  | { type: "APPLY_SEGMENT_CACHE"; payload: { clipIds: string[]; cacheId: string; compositionHash: string } }
  | { type: "INVALIDATE_SEGMENT_CACHE"; payload: { clipIds: string[] } }

  // ── Preview Guide Overlays (UI-only, never in export) ──────────────────
  | { type: "SET_GUIDES"; payload: { visible?: boolean; snapToGuides?: boolean; composition?: Partial<PreviewGuideState["composition"]>; aspectRatio?: Partial<PreviewGuideState["aspectRatio"]>; safeZone?: { enabled?: boolean; presetId?: string | null; visibleKinds?: Partial<Record<import("../../scene/guides/types").SafeZoneKind, boolean>>; opacity?: number }; customOverlay?: Partial<PreviewGuideState["customOverlay"]> } }

  // ── Ripple Delete (canonical timeline primitive) ───────────────────────
  | { type: "RIPPLE_DELETE"; payload: { regions: { from: number; to: number }[]; scope: { mode: "all-unlocked" } | { mode: "selected-tracks"; trackIds: string[] }; preserveLinkedSync?: boolean } }
 | { type: "RESOLVE_OVERWRITE"; payload: { clipIds: string[] } };

