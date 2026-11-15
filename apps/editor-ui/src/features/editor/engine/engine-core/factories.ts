import type { Project, Track, Clip, Sequence, Transition, Transform } from "./types";
import { nanoid } from "./types";

export function createEmptyProject(overrides?: Partial<Project>): Project {
  const seqId = nanoid();
  
  const videoTrack = createTrack("video", { name: "V1", order: 0 });
  const audioTrack = createTrack("audio", { name: "A1", order: 1 });

  // Pair V1 <-> A1 by stable track identity (NOT by name — names are UI).
  videoTrack.pairedTrackId = audioTrack.id;
  audioTrack.pairedTrackId = videoTrack.id;
  
  const seq: Sequence = {
    id: seqId,
    name: "Main",
    duration: 10000,
    fps: 30,
    canvas: { width: 1080, height: 1920 },
    trackIds: [videoTrack.id, audioTrack.id], // Video above, Audio at bottom
    background: { type: "color", value: "#000000" },
  };
  
  return {
    id: nanoid(),
    name: "Untitled Project",
    version: 1,
    rootSequenceId: seqId,
    sequences: { [seqId]: seq },
    tracks: { [videoTrack.id]: videoTrack, [audioTrack.id]: audioTrack },
    clips: {},
    assets: {},
    effects: {},
    transitions: {},
    captions: {},
    keyframes: {},
    markers: {},
    ui: {
      selection: [],
      playheadTime: 0,
      isPlaying: false,
      playbackRate: 1,
      markIn: null,
      markOut: null,
      zoom: 0.1,
      scrollX: 0,
      scrollY: 0,
      timelineVisible: true,
      activeMenuItem: null,
      showMenuItem: false,
      showControlItem: false,
      showToolboxItem: false,
      activeToolboxItem: null,
      floatingControl: null,
      drawerOpen: false,
      controItemDrawerOpen: false,
      typeControlItem: "",
      labelControlItem: "",
      cropTarget: null,
      cropArea: [0, 0, 0, 0],
      cropSrc: "",
      cropElement: null,
      cropFileLoading: false,
      cropStep: 0,
      cropScale: 1,
      cropSize: { width: 0, height: 0 },
      projectId: "",
      exporting: false,
      exportType: "mp4",
      exportProgress: 0,
      exportOutput: null,
      displayProgressModal: false,
      exportStage: "",
      exportDetail: "",
      exportElapsedMs: 0,
      exportEstimatedMs: 0,
      exportTotalFrames: 0,
      exportCurrentFrame: 0,
      valueFolder: "",
      folderVideos: [],
      showVideoScopes: false,
      activeTool: "select",
      workspace: "edit",
      rotoscopePanelOpen: false,
      sendTextBehindRotoscopeSubject: false,
      audioGraphPanelOpen: false,
      guides: {
        visible: true,
        composition: {
          enabled: false,
          type: "none",
          opacity: 0.55,
          lineWidth: 1,
          color: "rgba(255,255,255,0.85)",
        },
        aspectRatio: {
          enabled: false,
          preset: null,
          ratio: null,
          customRatio: null,
          maskOpacity: 0.45,
          borderEnabled: true,
        },
        safeZone: {
          enabled: false,
          presetId: null,
          visibleKinds: { action: true, title: true, subtitle: false, platform: false },
          opacity: 0.55,
        },
        customOverlay: {
          enabled: false,
          assetId: null,
          opacity: 1,
          scale: 1,
          position: { x: 0.5, y: 0.5 },
        },
      },
    },
    uploads: [],
    folders: [],
    mediaAssets: [],
    showUploadModal: false,
    fonts: [],
    keyframesByClip: {},
    sceneMoveableRef: null,
    background: { type: "color", value: "transparent" },
    viewTimeline: true,
    timelineMarkers: [],
    globalGrading: {
      enabled: false,
      params: {},
    },
    masterVolume: 1,
    ...overrides,
  };
}

export function createTrack(type: Track["type"], overrides?: Partial<Track>): Track {
  const group: Track["group"] = type === "caption" ? "subtitle" 
    : type === "text" ? "text" 
    : type === "video" || type === "overlay" ? "video" 
    : type === "motion-graphic" ? "video"
    : "audio";
  
  const prefix = group === "subtitle" ? "S" : group === "text" ? "T" : group === "video" ? "V" : "A";
  const trackNumber = overrides?.name ? parseInt(overrides.name.replace(prefix, '')) || 1 : 1;
  
  return {
    id: nanoid(),
    type,
    group,
    name: `${prefix}${trackNumber}`,
    order: overrides?.order ?? 0,
    locked: false,
    muted: false,
    hidden: false,
    clipIds: [],
    solo: false,
    appliedEffects: [],
    ...overrides,
  };
}

/**
 * Clamp a playhead position so it never exceeds the project's actual content.
 *
 * Upper bound = min(seq.duration, naturalEndMs), where naturalEndMs is the
 * max clip `display.to` across all clips in the project.  When no clips
 * exist (early init before content is loaded), falls back to seq.duration
 * so the playhead isn't locked to 0.
 *
 * Every playhead write path MUST funnel through this helper — the reducer,
 * LOAD_PROJECT, and the legacy adapter — to guarantee a single source of
 * truth for the "last playable content frame" boundary.
 */
export function clampPlayheadToContent(project: Project, timeMs: number): number {
  const seq = project.sequences[project.rootSequenceId];
  const seqDuration = seq?.duration ?? 10000;
  const clipValues = Object.values(project.clips ?? {});
  const naturalEnd = clipValues.length > 0
    ? Math.max(...clipValues.map(c => c?.display?.to ?? 0))
    : 0;
  // When timeline is empty, allow free playhead movement — don't lock to 10s.
  // User can scrub anywhere to inspect time; timeline will extend visually.
  if (clipValues.length === 0 || naturalEnd === 0) {
    return Math.max(0, timeMs);
  }
  const upperBound = Math.min(seqDuration, naturalEnd);
  return Math.max(0, Math.min(upperBound, timeMs));
}

// ── Track type validation for clip moves ──
const CLIP_TYPE_TO_TRACK_GROUP: Record<string, Track["group"]> = {
  video: "video",
  image: "video",
  audio: "audio",
  text: "text",
  caption: "subtitle",
  overlay: "video",
  shape: "video",
  transition: "video",
  colormatte: "video",
  adjustment: "video",
  "motion-graphic": "video",
};

export function validateClipMoveToTrack(clipType: string, targetTrackGroup: Track["group"]): boolean {
  const requiredGroup = CLIP_TYPE_TO_TRACK_GROUP[clipType];
  return requiredGroup === targetTrackGroup;
}

export function getTrackGroup(track: { type: string; group?: string }): Track["group"] {
  if (track.group === "subtitle" || track.group === "text" || track.group === "video" || track.group === "audio") {
    return track.group;
  }
  return track.type === "audio" ? "audio" : track.type === "caption" ? "subtitle" : track.type === "text" ? "text" : "video";
}

/**
 * Get all clip IDs that belong to the same link group as the given clip.
 * Returns an array containing just the clipId if the clip is not linked.
 */
export function getLinkedClipIds(state: { clips: Record<string, Clip> }, clipId: string): string[] {
  const clip = state.clips[clipId];
  if (!clip || !clip.linkGroupId) return [clipId];
  const groupId = clip.linkGroupId;
  return Object.values(state.clips)
    .filter((c) => c.linkGroupId === groupId)
    .map((c) => c.id);
}

// ─── Commands ─────────────────────────────────────────────────────────────────
// Every command must be explicitly handled in the reducer below.
// No command may rely on sentinel/marker fields in details.

