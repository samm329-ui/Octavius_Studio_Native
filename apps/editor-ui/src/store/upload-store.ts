/**
 * upload-store - Pure React implementation
 * Uses engine store for state, no Zustand
 */

import { useCallback } from "react";
import { extractAudioOnly } from "@/features/editor/utils/media-extraction";
import { resolveExtractedAudioWindow } from "./extracted-audio-window";
import {
  engineStore,
  createTrack,
  getTrackGroup,
  nanoid,
  type Clip,
  type EditorCommand,
  type MediaAsset,
  type UploadedFile,
  type ProjectFolder,
} from "@/features/editor/engine/engine-core";
import {
  addTrack,
  addClip,
  selectClip,
  setCanvas,
  setFps,
  addUpload as addUploadCmd,
  removeUpload as removeUploadCmd,
  clearUploads as clearUploadsCmd,
  addFolder as addFolderCmd,
  removeFolder as removeFolderCmd,
  renameFolder as renameFolderCmd,
  moveFileToFolder as moveFileToFolderCmd,
  addMediaAsset as addMediaAssetCmd,
  setUploadModal,
  linkClips,
} from "@/features/editor/engine/commands";
import { selectSequenceTracks, selectTracksByGroup, selectPairedAudioTrack } from "@/features/editor/engine/selectors";
import {
  dispatchEditorCommand,
  dispatchEditorCommands,
} from "@/features/editor/bridge/dispatch-facade";
import { useUploads, useFolders, useMediaAssets, useShowUploadModal } from "@/features/editor/engine";
import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
import { invokeNative } from "@/features/editor/bridge/native-invoke";
import { nativeFileUrl, preferredMediaSrc } from "@/features/editor/bridge/native-asset-url";
import { driveNativeTransport } from "@/features/editor/player/native-transport-driver";
import { driveNativeAudio } from "@/features/editor/player/native-audio-driver";
import { refreshNativePreviewNow } from "@/features/editor/player/native-preview-scrub";
import { getNativeTransport } from "@/features/editor/player/native-transport";

/**
 * Ordered native readiness for clips whose mirror was intentionally moved off
 * the insertion await. A companion audio clip must not reach the Rust reducer
 * before its video clip; this promise preserves that ordering while keeping
 * the UI insertion prompt.
 */
const clipNativeReady = new Map<string, Promise<void>>();

/**
 * Record one timeline-readiness milestone.
 *
 * Previously these were `console.debug` only, which the app's BASIC logging
 * level suppresses — so insertion latency was unmeasurable. This emits at
 * `console.log` (always visible) AND forwards the value to the native
 * instrumentation ring (`octavius_record_timeline_metric`), so the number is
 * readable via `octavius_timeline_metrics` without a DevTools connection.
 *
 * Instrumentation only: it never blocks or alters the insertion path (the
 * native call is fire-and-forget and its result is discarded).
 */
function recordTimelineMetric(stage: string, elapsedMs: number, id?: string): void {
  const rounded = Math.round(elapsedMs * 1000) / 1000;
  console.log(`[timeline-readiness] ${stage}`, { id: id ?? null, elapsedMs: rounded });
  if (isNativeShell()) {
    invokeNative("octavius_record_timeline_metric", {
      stage,
      elapsedMs: rounded,
      clipId: id ?? null,
    })?.catch(() => {
      /* diagnostics must never disturb the edit */
    });
  }
}

export function useUploadStore() {
  const uploads = useUploads();
  const folders = useFolders();
  const mediaAssets = useMediaAssets();
  const showUploadModal = useShowUploadModal();

  return {
    uploads,
    folders,
    mediaAssets,
    showUploadModal,
  };
}

export function useUploadStoreWithActions() {
  const uploads = useUploads();
  const folders = useFolders();
  const mediaAssets = useMediaAssets();
  const showUploadModal = useShowUploadModal();

  const addUpload = useCallback((upload: UploadedFile) => {
    engineStore.dispatch(addUploadCmd(upload));
  }, []);

  const addFolder = useCallback((folder: ProjectFolder) => {
    engineStore.dispatch(addFolderCmd(folder));
  }, []);

  const removeFolderAction = useCallback((id: string) => {
    engineStore.dispatch(removeFolderCmd(id));
  }, []);

  const renameFolderAction = useCallback((id: string, name: string) => {
    engineStore.dispatch(renameFolderCmd(id, name));
  }, []);

  const moveFileToFolderAction = useCallback((fileId: string, folderId: string | null) => {
    engineStore.dispatch(moveFileToFolderCmd(fileId, folderId));
  }, []);

  const addMediaAssetAction = useCallback((asset: MediaAsset) => {
    engineStore.dispatch(addMediaAssetCmd(asset));
  }, []);

  const removeUploadAction = useCallback((id: string) => {
    engineStore.dispatch(removeUploadCmd(id));
  }, []);

  const clearUploadsAction = useCallback(() => {
    engineStore.dispatch(clearUploadsCmd());
  }, []);

  const setShowUploadModalAction = useCallback((show: boolean) => {
    engineStore.dispatch(setUploadModal(show));
  }, []);

  return {
    uploads,
    folders,
    mediaAssets,
    showUploadModal,
    addUpload,
    addFolder,
    removeFolder: removeFolderAction,
    renameFolder: renameFolderAction,
    moveFileToFolder: moveFileToFolderAction,
    addMediaAsset: addMediaAssetAction,
    removeUpload: removeUploadAction,
    clearUploads: clearUploadsAction,
    setShowUploadModal: setShowUploadModalAction,
  };
}

// Track type validation for file types
const FILE_TYPE_TO_TRACK_GROUP: Record<string, "video" | "audio" | "text" | "subtitle"> = {
  video: "video",
  image: "video",
  audio: "audio",
  text: "text",
  caption: "subtitle",
  adjustment: "video",
  colormatte: "video",
  overlay: "video",
  shape: "video",
  transition: "video",
};

export function getTrackGroupForFileType(fileType: string): "video" | "audio" | "text" | "subtitle" {
  return FILE_TYPE_TO_TRACK_GROUP[fileType] || "video";
}

export function validateFileTypeForTrack(fileType: string, trackGroup: string): { valid: boolean; error: string | null } {
  const requiredGroup = getTrackGroupForFileType(fileType);
  
  if (trackGroup !== requiredGroup) {
    const trackGroupLabel = trackGroup === "video" ? "Video" : trackGroup === "audio" ? "Audio" : trackGroup === "text" ? "Text" : "Subtitle";
    const fileGroupLabel = requiredGroup === "video" ? "Video/Image" : requiredGroup === "audio" ? "Audio" : requiredGroup === "text" ? "Text" : "Caption";
    
    return {
      valid: false,
      error: `${fileGroupLabel} clips cannot be moved to ${trackGroupLabel} tracks`,
    };
  }
  
  return { valid: true, error: null };
}

export { type UploadedFile, type ProjectFolder };

export interface MediaInsertionRange {
  sourceInMs?: number;
  sourceOutMs?: number;
}

export interface ResolvedInsertionRange {
  sourceInMs: number;
  sourceOutMs: number;
  durationMs: number;
}

export function resolveMediaInsertionRange(totalDurationMs: number, range?: MediaInsertionRange): ResolvedInsertionRange {
  const safeTotal = Number.isFinite(totalDurationMs) && totalDurationMs > 0 ? totalDurationMs : 0;
  const rawIn = range?.sourceInMs;
  const rawOut = range?.sourceOutMs;
  const sourceInMs =
    rawIn !== undefined && Number.isFinite(rawIn)
      ? Math.min(Math.max(rawIn, 0), safeTotal)
      : 0;
  const sourceOutMs =
    rawOut !== undefined && Number.isFinite(rawOut)
      ? Math.min(Math.max(rawOut, sourceInMs), safeTotal)
      : safeTotal;
  if (rawIn === 0 && rawOut === 0) {
    return { sourceInMs: 0, sourceOutMs: safeTotal, durationMs: safeTotal };
  }
  return { sourceInMs, sourceOutMs, durationMs: sourceOutMs - sourceInMs };
}

// ── Unknown metadata stays unknown — never fabricated ──
//
// A probe that cannot determine duration/fps/dimensions reports `undefined`.
// Inventing 5s / 30fps / 1920×1080 here is what corrupted timeline geometry
// and project settings for perfectly valid files. The only default below is
// the still-image hold duration, which is an explicit UI convention for media
// that has no temporal extent (stills), not probe data.
export const STILL_IMAGE_DEFAULT_DURATION_SEC = 5;

/** Finite positive seconds, or `undefined` when the probe could not tell. */
function knownDurationSec(raw: unknown): number | undefined {
  const n = typeof raw === "number" ? raw : Number(raw);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

/** Finite positive number, or `undefined` when the probe could not tell. */
function knownPositive(raw: unknown): number | undefined {
  const n = typeof raw === "number" ? raw : Number(raw);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

/** True for uploads with no temporal extent: a hold duration is a UI choice. */
function isStillUpload(type: UploadedFile["type"]): boolean {
  return type === "image" || type === "adjustment" || type === "colormatte";
}
function finiteDisplayToValues(clips: Record<string, Clip | undefined>): number[] {
  return Object.values(clips)
    .map((c) => c?.display?.to)
    .filter((v): v is number => typeof v === "number" && Number.isFinite(v));
}

// ── Extracted-audio companion: the blob the native resolver cannot open ──

/**
 * Point an extracted-audio clip at project-owned NATIVE storage.
 *
 * `extractAudioOnly` re-encodes the audio into a brand-new `blob:`. The native
 * resolver cannot open a `blob:` URL, and the companion clip is the only audio
 * in the timeline (the video clip is muted on purpose), so leaving it as a blob
 * makes the whole project silent while every other symptom looks healthy.
 *
 * Streams the extracted bytes through the same ingest path as the original
 * upload and returns the asset-protocol URL PLUS the ingested file's native
 * identity. The caller must write BOTH into the companion clip:
 *
 * - `details.src` = the asset URL (what the webview/waveform loads);
 * - `details.nativePath` = the absolute stored path (what
 *   `octavius_media::resolve_clip_media` prefers — no URL decoding, no asset
 *   scope, no dependence on the webview's authorization).
 *
 * Falls back to the blob URL with no native identity when there is no shell
 * or the ingest fails — the browser build genuinely needs the blob, and a
 * failed native ingest must not lose the extracted audio.
 */
async function adoptExtractedAudioUrl(extracted: {
  url: string;
  file: File;
}): Promise<{
  url: string;
  nativePath: string;
  assetId: string;
  durationSec?: number;
  sizeBytes?: number;
  contentHash?: string;
  displayName: string;
}> {
  if (!isNativeShell())
    throw new Error(
      "Extracted audio requires the native shell; refusing to leave a blob-only companion clip.",
    );
  const { streamFileToNativeStorage } = await import(
    "@/features/editor/bridge/native-ingest"
  );
  const rawName = (extracted.file.name || "extracted-audio.wav").trim();
  const fileName = rawName.toLowerCase().endsWith(".wav")
    ? rawName
    : `${rawName.replace(/\.[a-z0-9]+$/i, "") || "extracted-audio"}.wav`;
  const imported = await streamFileToNativeStorage(extracted.file, fileName);
  if (!imported.path || !imported.id)
    throw new Error(
      "Native ingest of extracted audio finished without a stored path/identity; refusing to leave a blob-only companion clip.",
    );
  return {
    url: nativeFileUrl(imported.path),
    nativePath: imported.path,
    assetId: imported.id,
    durationSec:
      typeof imported.duration_ms === "number"
        ? imported.duration_ms / 1000
        : undefined,
    sizeBytes: imported.size_bytes ?? undefined,
    contentHash: imported.content_hash ?? undefined,
    displayName: imported.source_name || imported.name || fileName,
  };
}

// ── Native media is always resolvable ──
//
// `blob:` URLs die with the document, so the old browser pipeline needed a
// liveness probe (`isBlobUrlAlive`) and an OPFS fallback (`resolvePlayableSource`)
// to recover a dead clip. Native import writes an asset-protocol URL pointing at
// a real file in project storage, so a stored upload's source is resolvable by
// construction — there is nothing to probe and nothing to recover. Keeping the
// dead-string check would only reintroduce the failure it was written for.

/**
 * PRA-05: the ONE gap-fit placement computation shared by every
 * track-target branch of `addFileToTimeline`.
 *
 * Contract: the insertion position derives from the actual drop time —
 * including on EMPTY tracks (the old code fell through to 0 there, so a
 * drop at +400px landed at the origin regardless of scroll/zoom). With no
 * drop time (the "+" append gestures) the clip appends after the last
 * finite clip end. Source range is never consulted here: position and
 * trim are independent axes and must stay that way.
 */
export function resolveGapFitStartMs(
  trackClips: readonly { display: { from: number; to: number } }[],
  dropTimeMs: number | undefined,
  durationMs: number,
): number {
  const finiteEnds = trackClips
    .map((c) => c.display.to)
    .filter((v): v is number => Number.isFinite(v));
  const appendMs = finiteEnds.length > 0 ? Math.max(...finiteEnds) : 0;
  if (dropTimeMs === undefined) return appendMs;
  const sorted = trackClips
    .filter((c) => Number.isFinite(c.display.from) && Number.isFinite(c.display.to))
    .slice()
    .sort((a, b) => a.display.from - b.display.from);
  if (sorted.length === 0) return Math.max(0, dropTimeMs);
  for (let i = 0; i < sorted.length; i++) {
    const gapStart = i === 0 ? 0 : sorted[i - 1].display.to;
    const gapEnd = sorted[i].display.from;
    if (dropTimeMs >= gapStart && dropTimeMs + durationMs <= gapEnd) {
      return dropTimeMs;
    }
  }
  const lastClip = sorted[sorted.length - 1];
  if (dropTimeMs >= lastClip.display.to || dropTimeMs < sorted[0].display.from) {
    return dropTimeMs;
  }
  return lastClip.display.to;
}

export async function addFileToTimeline(
  upload: UploadedFile,
  targetTrackId?: string,
  dropTimeMs?: number,
  range?: MediaInsertionRange,
  placementMode: "gapFit" | "exact" = "gapFit"
): Promise<{ success: boolean; error: string | null; clipId?: string }> {
  // Unknown probe values pass through untouched — covers Pexels,
  // research-download, and direct imports. Fabricating duration/fps/dimensions
  // here is what mis-timed clips and mis-set project settings; the explicit
  // checks below decide what an unknown value means for each upload kind.
  const insertionT0 = performance.now();
  console.log("[addFileToTimeline] upload:", upload.fileName, "type:", upload.type, "targetTrackId:", targetTrackId?.slice(0,6), "dropTimeMs:", dropTimeMs);

  // Resolve the clip's temporal extent. Stills use the documented hold
  // duration; video/audio REQUIRE a measured duration — a timeline clip
  // cannot be honest about its geometry without one, and the library row is
  // already imported, so refusing placement loses nothing but a lie.
  const measuredSec = knownDurationSec((upload as any).duration);
  const sourceDurationSec =
    measuredSec ?? (isStillUpload(upload.type) ? STILL_IMAGE_DEFAULT_DURATION_SEC : undefined);
  if (sourceDurationSec === undefined) {
    return {
      success: false,
      error:
        "Media duration is unknown — the file imported but its length could not be determined. Please re-import or re-probe the file.",
    };
  }

  // Resolve playable source before placing: dead blob URLs (after reload) must recover via assetRef.
  // Native-preview fixation: when the upload carries a native reference,
  // the asset-protocol URL wins over any blob URL — it is the only `src`
  // value `octavius_media::resolve_media_source` can decode, so both the
  // TS clip (`details.src`) and the Rust mirror receive it. A bare `blob:`
  // src would make the native renderer skip the clip (black monitor) while
  // the web player still shows video.
  const nativeSrc = preferredMediaSrc({ nativePath: upload.nativePath, objectUrl: upload.objectUrl });
  const needsPlayableSource = upload.type === "video" || upload.type === "image" || upload.type === "audio";
  let playableSrc: string | null = nativeSrc || upload.objectUrl || null;
  // [media-debug] timeline diagnosis: what the clip's src resolves to.
  console.debug("[media-debug] addFileToTimeline source resolution", {
    fileName: upload.fileName,
    type: upload.type,
    uploadObjectUrl: upload.objectUrl,
    uploadNativePath: upload.nativePath ?? null,
    nativeSrc,
    playableSrc,
    rowRewritten: needsPlayableSource && !!nativeSrc && nativeSrc !== upload.objectUrl,
  });
  // A native source is preferred even when `objectUrl` already holds something
  // playable, and the row is rewritten so every later read of `details.src`
  // agrees with the asset the Rust decoder will open.
  if (needsPlayableSource && nativeSrc && nativeSrc !== upload.objectUrl) {
    upload = { ...upload, objectUrl: nativeSrc } as UploadedFile;
  }
  if (needsPlayableSource && !playableSrc) {
    // Only reachable by a row imported before native-only import landed, or
    // synthesized by a menu-item with no source at all. Nothing to recover:
    // there is no OPFS second copy to fall back on any more.
    return { success: false, error: "Media file missing — please re-import." };
  }

  const state = engineStore.getState();
  
  // Check if this is the FIRST clip - if so, set project settings
  const existingClips = Object.keys(state.clips || {}).length;
  const rootSeqId = state.rootSequenceId;
  const sequence = rootSeqId ? state.sequences[rootSeqId] : null;
  
  if (existingClips === 0 && upload.type === "video") {
    // First video sets PROJECT settings — but ONLY from measured values. An
    // unknown dimension/fps must leave the project defaults alone, never stamp
    // an arbitrary 1920×1080@30 over them.
    const projectWidth = knownPositive((upload as any).width);
    const projectHeight = knownPositive((upload as any).height);
    const projectFps = knownPositive((upload as any).fps);

    if (projectWidth !== undefined && projectHeight !== undefined) {
      dispatchEditorCommand(setCanvas(projectWidth, projectHeight));
    }
    if (projectFps !== undefined) {
      dispatchEditorCommand(setFps(projectFps));
    }
  }

  const sourceRange = resolveMediaInsertionRange(sourceDurationSec * 1000, range);
  const durationSec = sourceRange.durationMs / 1000;
  const durationMs = sourceRange.durationMs;
  const playheadTime = state.ui?.playheadTime ?? 0;

  type ClipType = Clip["type"];
  const clipType: ClipType =
    upload.type === "audio"
      ? "audio"
      : upload.type === "image"
      ? "image"
      : upload.type === "adjustment"
      ? "adjustment"
      : upload.type === "colormatte"
      ? "colormatte"
      : "video";

  type TrackType = "video" | "audio" | "text" | "caption" | "overlay";
  
  let trackType: TrackType;
  let trackGroup: "video" | "audio" | "text" | "subtitle";
  
  // Enforce strict track assignment based on file type
  if (upload.type === "audio") {
    // Audio MUST go to audio track only
    trackType = "audio";
    trackGroup = "audio";
  } else if (upload.type === "image") {
    // Image goes to video track (for display)
    trackType = "video";
    trackGroup = "video";
  } else if (upload.type === "video") {
    // Video MUST go to video track only
    trackType = "video";
    trackGroup = "video";
  } else if (upload.type === "adjustment" || upload.type === "colormatte") {
    // Adjustment layer and color matte go to video track
    trackType = "video";
    trackGroup = "video";
  } else {
    // Default to video track for unknown types
    trackType = "video";
    trackGroup = "video";
  }
  
  // If a specific target track is provided, use it directly
  let targetTrack: ReturnType<typeof createTrack> | undefined;
  let startMs = 0;
  
  if (targetTrackId) {
    // Use the specified track
    targetTrack = state.tracks[targetTrackId];
    if (!targetTrack) {
      return { success: false, error: "Target track not found" };
    }

    // VALIDATE: Check if file type is allowed on this track
    const trackGroup = getTrackGroup(targetTrack);
    const uploadType = upload.type || "video";
    const validation = validateFileTypeForTrack(uploadType, trackGroup);
    if (!validation.valid) {
      return { success: false, error: validation.error };
    }

    // Get existing clips on this track
    const trackClips = Object.values(state.clips).filter(
      c => c && c.trackId === targetTrackId
    ) as Clip[];

    if (dropTimeMs !== undefined && placementMode === "exact") {
      // Source Monitor Insert/Overwrite: the edit point is authoritative.
      // Never gap-fit here — the caller resolves overlaps explicitly with a
      // typed RESOLVE_OVERWRITE command, or ripples followers with MOVE_CLIP.
      startMs = Math.max(0, dropTimeMs);
    } else {
      // PRA-05: one gap-fit authority for every branch — empty tracks now
      // honor the drop position instead of collapsing to 0.
      startMs = resolveGapFitStartMs(trackClips, dropTimeMs, durationMs);
    }
  }
  
  // Get tracks from the correct group (only if no specific target)
  let existingTracks: ReturnType<typeof createTrack>[] = [];
  if (!targetTrack) {
    existingTracks = selectTracksByGroup(trackGroup)(state);
  }
  
  const trackNumber = !targetTrack ? existingTracks.length + 1 : 1;
  const prefix = trackGroup === "video" ? "V" : trackGroup === "audio" ? "A" : trackGroup === "text" ? "T" : "S";
  const trackName = !targetTrack ? `${prefix}${trackNumber}` : targetTrack.name;
  
  let track: ReturnType<typeof createTrack> | undefined;
  // Whether the lane below is brand new (vs. an existing lane we appended to).
  // New lanes must travel to Rust together with the clip in ONE ordered batch —
  // two un-awaited mirrors can arrive out of order and Rust's reducer declines
  // ADD_CLIP whose track does not exist yet (the "clip shows but native preview
  // is black" divergence). See dispatch-facade:dispatchEditorCommands.
  let createdNewTrack = false;
  
  if (targetTrack) {
    // Use provided track
    track = targetTrack;
  } else if (existingTracks.length > 0) {
    // Find the empty track or the one with lowest end time
    let bestTrack = existingTracks[0];
    let maxEndMs = 0;
    
    for (const t of existingTracks) {
      const trackClips = Object.values(state.clips).filter(
        c => c && c.trackId === t.id
      );
      if (trackClips.length > 0) {
        const finiteEnds = trackClips.map(c => c.display.to).filter((v): v is number => Number.isFinite(v));
        const lastEnd = finiteEnds.length > 0 ? Math.max(...finiteEnds) : 0;
        if (lastEnd > maxEndMs) {
          maxEndMs = lastEnd;
          bestTrack = t;
        }
      } else if (maxEndMs === 0) {
        bestTrack = t;
      }
    }
    
    track = bestTrack;
    if (placementMode === "exact" && dropTimeMs !== undefined) {
      // Source Monitor edit: the playhead is authoritative even without an
      // explicit lane. Do not append to the lane end here.
      startMs = Math.max(0, dropTimeMs);
    } else {
      const trackClips = Object.values(state.clips).filter(
        c => c && c.trackId === track!.id
      );
      startMs = resolveGapFitStartMs(trackClips, dropTimeMs, durationMs);
    }
  } else {
    // Create new track with proper name and order
    const newOrder = existingTracks.length;
    const newTrackName = `${prefix}${newOrder + 1}`;
    track = createTrack(trackType, {
      name: newTrackName,
      order: newOrder,
    });
    createdNewTrack = true;
    console.log("[addFileToTimeline] creating new track:", newTrackName, track.id.slice(0,6), "for", upload.fileName);
    startMs =
      dropTimeMs !== undefined ? Math.max(0, dropTimeMs) : 0;
  }

  // D15: a locked lane refuses the drop - and the drop must SAY so. The
  // reducer already refuses ADD_CLIP on it, but this function returned
  // success anyway, so the UI reported a successful drop, selected a clip
  // that did not exist and never removed the preview lane.
  if (track.locked) {
    return { success: false, error: `Track ${track.name} is locked` };
  }

  // Final invariant: never insert non-finite display
  if (!Number.isFinite(startMs) || !Number.isFinite(durationMs) || durationMs <= 0) {
    return { success: false, error: "Invalid clip timing — please re-import the media." };
  }
  const finalFrom = startMs;
  const finalTo = startMs + durationMs;
  if (!Number.isFinite(finalFrom) || !Number.isFinite(finalTo) || finalTo <= finalFrom) {
    return { success: false, error: "Invalid clip timing — please re-import the media." };
  }

  const clipId = nanoid();
  const clip: Clip = {
    id: clipId,
    type: clipType,
    trackId: track.id,
    assetId: upload.id,
    name: upload.fileName,
    display: { from: finalFrom, to: finalTo },
    trim: { from: sourceRange.sourceInMs, to: sourceRange.sourceOutMs },
    transform: {
      x: 0,
      y: 0,
      scaleX: 1,
      scaleY: 1,
      rotate: 0,
      opacity: 1,
      flipX: false,
      flipY: false,
      anchorX: 0.5,
      anchorY: 0.5,
    },
    details: {
      src: playableSrc ?? upload.objectUrl,
      // Canonical native identity, mirroring the extracted-audio companion:
      // `octavius_media::resolve_clip_media` prefers `nativePath` outright, so
      // every imported clip carries it. Clips without one (pre-native rows)
      // keep resolving through `src` exactly as before.
      ...(upload.nativePath ? { nativePath: upload.nativePath } : {}),
      // Unknown dimensions are 0, never a fabricated 1920×1080: the native
      // renderer (`canonical_details`) treats non-positive dims as unknown and
      // falls back to canvas units, while the decoder supplies real pixels.
      width: upload.width ?? 0,
      height: upload.height ?? 0,
      name: upload.fileName,
      volume: 100,
      playbackRate: 1,
      ...(upload.type === "audio" ? { audioSourceType: "standalone" as const } : {}),
      ...(upload.type === "colormatte" ? { color: upload.color } : {}),
    },
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
    // Measured rate or unknown — never a fabricated 30. Unknown stays unknown
    // so future VFR-aware timing can distinguish "not probed" from "is 30".
    sourceFps: knownPositive((upload as any).fps),
    sourceDuration: sourceDurationSec,
    insertionIn: sourceRange.sourceInMs,
    insertionOut: sourceRange.sourceOutMs,
    metadata: {
      previewUrl: upload.type === "video" ? (playableSrc ?? upload.objectUrl) : undefined,
      duration: sourceDurationSec,
      width: upload.width,
      height: upload.height,
      fps: knownPositive((upload as any).fps),
    },
  };

  // [media-debug] timeline diagnosis: the exact clip identity the renderers get.
  console.debug("[media-debug] addFileToTimeline placing clip", {
    clipId,
    name: clip.name,
    clipType,
    assetId: clip.assetId,
    trackId: track.id,
    trackName: track.name,
    createdNewTrack,
    display: clip.display,
    trim: clip.trim,
    detailsSrc: (clip.details as any)?.src ?? null,
    detailsNativePath: (clip.details as any)?.nativePath ?? null,
    detailsWidth: (clip.details as any)?.width ?? null,
    detailsHeight: (clip.details as any)?.height ?? null,
    sourceFps: clip.sourceFps ?? null,
    sourceDuration: clip.sourceDuration ?? null,
  });
  const nativeBatch: EditorCommand[] = [];
  if (createdNewTrack) nativeBatch.push(addTrack(track));
  nativeBatch.push(addClip(clip, track.id));

  // The local leg of dispatchEditorCommands runs synchronously before it
  // returns its native-mirror promise, so the clip is already visible and
  // editable here. Waiting on the native mirror before returning made a
  // 15-20s project/IPC round trip look like a slow clip insertion. Keep the
  // ordered native batch (track before clip) but make preview readiness a
  // separate, later milestone.
  recordTimelineMetric("local-mutation-and-editability", performance.now() - insertionT0, clipId);
  const nativeMirrorT0 = performance.now();
  const nativeReady = dispatchEditorCommands(nativeBatch)
    .then(() => {
      recordTimelineMetric("native-mirror-ready", performance.now() - nativeMirrorT0, clipId);
      void dispatchEditorCommand(selectClip(clipId));

      // Reveal the new clip once Rust has it: move playhead + preview to the
      // clip's start so an append that lands off-screen is immediately visible.
      const seekTargetMs = finalFrom;
      void dispatchEditorCommand({ type: "SET_PLAYHEAD", payload: { timeMs: seekTargetMs } } as any);
      if (getNativeTransport()?.playing !== true) {
        void driveNativeTransport({ type: "seek", timeMs: seekTargetMs });
        void driveNativeAudio({ type: "seek", timeMs: seekTargetMs });
        refreshNativePreviewNow();
      }
      recordTimelineMetric("preview-reveal", performance.now() - nativeMirrorT0, clipId);
      window.dispatchEvent(
        new CustomEvent("timeline-preview-ready", {
          detail: { clipId, seekTargetMs },
        })
      );
    })
    .catch((error) => {
      console.warn("[timeline-readiness] native mirror failed for clip", clipId, error);
    });
  recordTimelineMetric("native-dispatch-sync", performance.now() - nativeMirrorT0, clipId);
  clipNativeReady.set(clipId, nativeReady);
  void nativeReady.finally(() => {
    clipNativeReady.delete(clipId);
  });

  // Extend sequence duration when the new clip exceeds the current bounds.
  // Use skipHistory so the undo stack stays clean (LOAD_PROJECT is otherwise undoable).
  const freshState = engineStore.getState();
  const currentSeq = freshState.sequences[freshState.rootSequenceId];
  if (currentSeq) {
    const newEndMs = startMs + durationMs;
    if (newEndMs > currentSeq.duration) {
      const updatedSeq = { ...currentSeq, duration: newEndMs };
      // LOCAL dispatch on purpose - NOT facade-routed.
      //
      // The Rust reducer DECLINES LoadProject by design ("full replace
      // handled by the loader", `reducer.rs`), so a mirrored LOAD_PROJECT is
      // reported as a decline: it threw "native declined LOAD_PROJECT
      // (reducer returned false)" on EVERY media insert, and the facade's
      // decline reconcile then re-hydrated the store from Rust truth - which
      // REVERTED the very duration extension this block performs.
      //
      // The native side does not need the mirror: its own ADD_CLIP reducer
      // extends the sequence itself (`seq.duration = seq.duration.max(clip_end)`),
      // so Rust's duration is already correct from the ADD_CLIP mirrored
      // above. This dispatch only has to update the TS store.
      //
      // Same rule as the other four LOAD_PROJECT sites (editor.tsx,
      // legacy-state-adapter.ts, native-authority-hydrate.ts,
      // ai/runtime/agent-tasks.ts) - see the comment at editor.tsx.
      engineStore.dispatch({
        type: "LOAD_PROJECT",
        payload: {
          project: {
            ...freshState,
            sequences: {
              ...freshState.sequences,
              [freshState.rootSequenceId]: updatedSeq,
            },
          },
        },
      });
    }
  }

  recordTimelineMetric("insertion-returned", performance.now() - insertionT0, clipId);
  return { success: true, error: null, clipId };
}

/**
 * Add a video to the timeline with proper audio extraction.
 * Creates a muted video clip on the video track and an extracted audio clip
 * on the audio track paired with that video track (Vn <-> An via pairedTrackId).
 * Extraction runs on ANY video track — not just V1.
 */
export async function addVideoWithAudioExtraction(
  upload: UploadedFile,
  targetTrackId?: string,
  dropTimeMs?: number,
  range?: MediaInsertionRange,
  placementMode: "gapFit" | "exact" = "gapFit",
  /** Called once every clip of this gesture (video + optional companion) is placed. */
  afterPlacement?: (clipIds: readonly string[]) => Promise<void> | void
): Promise<{
  success: boolean;
  error: string | null;
  videoClipId?: string | null;
  audioClipId?: string | null;
}> {
  // Splitting needs a measured duration to bound the extraction — and to place
  // two honest clips. Unknown stays unknown: refuse loudly, place nothing.
  const sourceDurationSec = knownDurationSec((upload as any).duration);
  if (sourceDurationSec === undefined) {
    return {
      success: false,
      error:
        "Media duration is unknown — the file imported but its length could not be determined. Please re-import or re-probe the file.",
      videoClipId: null,
      audioClipId: null,
    };
  }
  const sourceRange = resolveMediaInsertionRange(sourceDurationSec * 1000, range);
  // Native-preview fixation: prefer the asset-protocol URL for native
  // uploads (see addFileToTimeline) so the video clip's `details.src`
  // stays Rust-resolvable.
  const sourceUrl = preferredMediaSrc({ nativePath: upload.nativePath, objectUrl: upload.objectUrl });

  console.log("[audio-split] Starting audio extraction for:", upload.fileName, "source:", sourceUrl ? sourceUrl.slice(0, 60) : "null");
  // [media-debug] timeline diagnosis: full-fidelity split inputs.
  console.debug("[media-debug] audio-split enter", {
    fileName: upload.fileName,
    uploadId: upload.id,
    uploadType: upload.type,
    uploadObjectUrl: upload.objectUrl,
    uploadNativePath: upload.nativePath ?? null,
    uploadDuration: (upload as any).duration ?? null,
    sourceUrl,
    sourceUrlScheme: sourceUrl ? sourceUrl.split(":")[0] : null,
    sourceRange,
    targetTrackId: targetTrackId ?? null,
    dropTimeMs: dropTimeMs ?? null,
  });
  if (!sourceUrl) {
    return { success: false, error: "Media file missing — please re-import.", videoClipId: null, audioClipId: null };
  }
  // Keep upload in sync with the recovered URL for the downstream addFileToTimeline call
  const resolvedUpload: UploadedFile = sourceUrl !== upload.objectUrl ? ({ ...upload, objectUrl: sourceUrl } as UploadedFile) : upload;

  // Stage 1 invariant: no timeline clip may reference a `blob:` URL in a
  // native project. Browser-side decode failures fall back to an audible
  // video-only clip (the video file itself still carries audio for the native
  // mixer). Native-ingest failures are NOT a fallback case: the placed video
  // clip stays audible and the companion simply never lands — a muted video
  // without a resolvable companion can never make the project silently lose
  // audio.
  //
  // PLACE FIRST, EXTRACT IN BACKGROUND: the full-file fetch + decode below
  // takes seconds on long videos — awaiting it before placement made drops
  // look dead for up to 10s. The video clip is placed immediately; the audio
  // companion (mute, paired track, wav ingest, linked clip) is dispatched as
  // soon as the extraction finishes. Selection is not re-stolen after the
  // user has already moved on.
  const result = await addFileToTimeline(resolvedUpload, targetTrackId, dropTimeMs, range, placementMode);
  if (!result.success) {
    return { success: false, error: result.error, videoClipId: null, audioClipId: null };
  }
  const videoClipId = result.clipId ?? null;
  const placedClipIds: string[] = videoClipId ? [videoClipId] : [];

  void (async () => {
    let extractedAudioUrl: string | undefined;
    let extractedAudioNativePath: string | undefined;
    let extractedAudioAssetId: string | undefined;
    let adoptedDisplayName: string | undefined;
    let adoptedDurationSec: number | undefined;
    let adoptedSizeBytes: number | undefined;
    let adoptedContentHash: string | undefined;
    // Native default: the audio companion references the ORIGINAL media asset.
    // The audio engine range-decodes its audio stream (Symphonia, FFmpeg
    // fallback) from the compressed source. This removes the eager whole-file
    // PCM WAV sidecar, its disk write and its startup delay. The WAV branch
    // below remains only as the off-shell/fallback path.
    let audioCompanionUsesOriginalSource = false;
    const audioPrepT0 = performance.now();

    const nativeSourcePath =
      upload.nativePath ||
      upload.filePath ||
      (sourceUrl.startsWith("http://asset.localhost") ? sourceUrl : undefined);

    if (isNativeShell() && nativeSourcePath && upload.nativePath && upload.id) {
      // Reuse the already-registered video asset. No new asset row, no copy and
      // no re-encode: clips are timestamped views over the same stored file.
      extractedAudioUrl = sourceUrl;
      extractedAudioNativePath = upload.nativePath;
      extractedAudioAssetId = upload.id;
      adoptedDisplayName = upload.fileName;
      adoptedDurationSec = sourceDurationSec;
      audioCompanionUsesOriginalSource = true;
      recordTimelineMetric("audio-ready", performance.now() - audioPrepT0, extractedAudioAssetId);
      window.dispatchEvent(
        new CustomEvent("timeline-audio-ready", { detail: { assetId: extractedAudioAssetId } })
      );
    } else if (isNativeShell() && nativeSourcePath) {
      try {
        const { nativeMediaClient } = await import(
          "@/features/editor/bridge/native-media-client"
        );
        const nativeImport = await nativeMediaClient.extractAudio(
          nativeSourcePath,
          sourceRange.sourceInMs,
          sourceRange.sourceOutMs
        );
        if (nativeImport && nativeImport.path && nativeImport.id) {
          extractedAudioUrl = nativeFileUrl(nativeImport.path);
          extractedAudioNativePath = nativeImport.path;
          extractedAudioAssetId = nativeImport.id;
          adoptedDisplayName =
            nativeImport.source_name ||
            nativeImport.name ||
            `${upload.fileName} (Audio).wav`;
          adoptedDurationSec =
            typeof nativeImport.duration_ms === "number"
              ? nativeImport.duration_ms / 1000
              : sourceDurationSec;
          adoptedSizeBytes = nativeImport.size_bytes ?? 0;
          adoptedContentHash = nativeImport.content_hash ?? undefined;
          recordTimelineMetric("audio-ready", performance.now() - audioPrepT0, extractedAudioAssetId);
          window.dispatchEvent(
            new CustomEvent("timeline-audio-ready", { detail: { assetId: extractedAudioAssetId } })
          );
        }
      } catch (nativeErr) {
        console.warn(
          "[audio-split] Native audio extraction failed; falling back to web audio decode",
          nativeErr
        );
      }
    }

    if (!extractedAudioAssetId) {
      let extracted: { url: string; file: File };
      try {
        const extraction = extractAudioOnly(
          sourceUrl,
          sourceRange.sourceInMs / 1000,
          sourceRange.sourceOutMs / 1000
        );
        // Watchdog: if metadata never loads / decode hangs, don't spin forever.
        const timeoutMs = 25000;
        extracted = await Promise.race([
          extraction,
          new Promise<never>((_, reject) =>
            window.setTimeout(
              () => reject(new Error("Audio extraction timed out")),
              timeoutMs
            )
          ),
        ]);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        console.warn(
          msg.includes("timed out")
            ? "[audio-split] Audio extraction timed out"
            : "[audio-split] Audio extraction failed",
          "— video clip stays audible",
          err
        );
        return;
      }
      let adopted: Awaited<ReturnType<typeof adoptExtractedAudioUrl>>;
      try {
        adopted = await adoptExtractedAudioUrl(extracted);
      } catch (err) {
        console.error(
          "[audio-split] native ingest of extracted audio failed; video clip stays audible",
          err
        );
        return;
      }
      extractedAudioUrl = adopted.url;
      extractedAudioNativePath = adopted.nativePath;
      extractedAudioAssetId = adopted.assetId;
      adoptedDisplayName = adopted.displayName;
      adoptedDurationSec = adopted.durationSec ?? sourceDurationSec;
      adoptedSizeBytes = adopted.sizeBytes ?? 0;
      adoptedContentHash = adopted.contentHash;
    }

    // Re-fetch state: the user may have deleted the video clip (or the whole
    // lane) while the extraction was running — a companion for a dead clip
    // must never land.
    const freshState = engineStore.getState();
    const videoClip = videoClipId ? (freshState.clips[videoClipId] as Clip | undefined) : undefined;
    if (!videoClip) {
      console.warn("[audio-split] video clip no longer exists — skipping audio companion");
      return;
    }
    // Mute the video clip (addFileToTimeline sets volume: 100).
    void dispatchEditorCommand({
      type: "UPDATE_CLIP",
      payload: { clipId: videoClip.id, details: { volume: 0 } },
    });

    const freshState2 = engineStore.getState();
    const videoTrackId = videoClip.trackId ?? targetTrackId;
    // Pairing via stable track identity (pairedTrackId), never track names.
    const audioTrack = ensurePairedAudioTrack(freshState2, videoTrackId);
    const videoStartMs = videoClip.display.from ?? 0;
    const videoEndMs = videoClip.display.to ?? videoStartMs + sourceRange.durationMs;

    // A freshly extracted WAV is a new native asset, so mirror it into the TS
    // store (media library, persistence, reopen). A direct-source companion
    // reuses the existing video asset and must not duplicate its registry row.
    const finalDisplayName = adoptedDisplayName || `${upload.fileName} (Audio).wav`;
    const finalDurationSec = adoptedDurationSec ?? sourceDurationSec;
    // Reusing the original source asset must NOT re-register it under the
    // companion: that would relabel a video as audio and break the video
    // clip's own media identity. Only a freshly extracted WAV is mirrored.
    if (!audioCompanionUsesOriginalSource) {
      const wavAsset: MediaAsset = {
        id: extractedAudioAssetId,
        name: finalDisplayName,
        kind: "audio",
        duration: finalDurationSec,
        nativePath: extractedAudioNativePath,
        // F3 step 2: the reducer replaces by id, so the mirror must carry the
        // storage identity or it would wipe the natively registered fields.
        // Extracted WAVs are always managed ingests.
        storageMode: "managed",
        ...(adoptedContentHash ? { contentHash: adoptedContentHash } : {}),
        ...(adoptedSizeBytes ? { sizeBytes: adoptedSizeBytes } : {}),
      };
      void dispatchEditorCommand(addMediaAssetCmd(wavAsset));
      void dispatchEditorCommand(
        addUploadCmd({
          id: extractedAudioAssetId,
          fileName: finalDisplayName,
          filePath: extractedAudioNativePath,
          fileSize: adoptedSizeBytes ?? 0,
          contentType: "audio/wav",
          type: "audio",
          objectUrl: extractedAudioUrl,
          nativePath: extractedAudioNativePath,
          status: "completed",
          progress: 100,
          createdAt: Date.now(),
          duration: finalDurationSec,
        } as UploadedFile),
      );
    }

    // Source-relative by construction: when the companion is the original
    // media, trim is a timestamp into that file (sourceIn/sourceOut). A WAV
    // slice, by contrast, starts at its own sample zero, so its media-relative
    // trim starts at 0. Mixing these timebases is what double-seeks the audio.
    const audioWindow = audioCompanionUsesOriginalSource
      ? {
          display: { from: videoStartMs, to: videoEndMs },
          trim: { from: sourceRange.sourceInMs, to: sourceRange.sourceOutMs },
          sourceDurationSec,
          insertionIn: sourceRange.sourceInMs,
          insertionOut: sourceRange.sourceOutMs,
        }
      : resolveExtractedAudioWindow({
          displayFromMs: videoStartMs,
          displayToMs: videoEndMs,
          assetDurationMs: adoptedDurationSec != null ? adoptedDurationSec * 1000 : null,
        });
    const audioClipId = nanoid();
    const audioClip: Clip = {
      id: audioClipId,
      type: "audio",
      trackId: audioTrack.id,
      // Direct-source companions intentionally share the video asset: both are
      // timestamped views over one stored file. Only the WAV fallback has its
      // own ingested asset identity.
      assetId: extractedAudioAssetId,
      name: upload.fileName,
      display: audioWindow.display,
      trim: audioWindow.trim,
      sourceDuration: audioWindow.sourceDurationSec,
      insertionIn: audioWindow.insertionIn,
      insertionOut: audioWindow.insertionOut,
      transform: {
        x: 0, y: 0, scaleX: 1, scaleY: 1,
        rotate: 0, opacity: 1, flipX: false, flipY: false,
        anchorX: 0.5, anchorY: 0.5,
      },
      details: {
        src: extractedAudioUrl,
        // Native identity for `octavius_media::resolve_clip_media` (preferred
        // over `src`, immune to asset-protocol scope/authorization failures).
        // Both paths guarantee a stored path: original source reuse carries
        // the source's, and adoptExtractedAudioUrl throws rather than
        // returning a blob-only fallback.
        nativePath: extractedAudioNativePath,
        width: 0, height: 0,
        name: upload.fileName,
        volume: 100,
        playbackRate: 1,
        audioSourceType: "extracted",
      },
      appliedEffects: [],
      effectIds: [],
      keyframeIds: [],
      metadata: {
        duration: audioWindow.sourceDurationSec,
      },
    };

    // Audio preparation was deliberately backgrounded, but the companion
    // clip must not reach the native reducer before its video clip mirror.
    const videoNativeReady = videoClipId ? clipNativeReady.get(videoClipId) : undefined;
    if (videoNativeReady) await videoNativeReady;

    void dispatchEditorCommand(addClip(audioClip, audioTrack.id));
    // Link the video clip to its audio companion via linkGroupId
    void dispatchEditorCommand(linkClips([videoClip.id, audioClipId]));
    placedClipIds.push(audioClipId);
  })().finally(() => {
    if (!afterPlacement) return;
    void Promise.resolve(afterPlacement(placedClipIds)).catch((error: unknown) => {
      console.error("[upload-store] post-placement edit failed", error);
    });
  });

  return { success: true, error: null, videoClipId, audioClipId: null };
}

export interface MediaDropPlacement {
  upload: UploadedFile;
  targetTrackId?: string;
  dropTimeMs?: number;
  range?: MediaInsertionRange;
  /** "exact" places at dropTimeMs verbatim for source Insert/Overwrite edits. */
  placementMode?: "gapFit" | "exact";
  /** Source Monitor stream restriction (Phase 3): "video" places the
   * video clip only (no audio companion extraction); "audio" places an
   * audio clip only. Absent = combined placement (existing behavior). */
  streamKind?: "video" | "audio";
  /** Runs after the gesture's last clip lands (video audio companion included). */
  afterPlacement?: (clipIds: readonly string[]) => Promise<void> | void;
}

export async function placeMediaDrop({
  upload,
  targetTrackId,
  dropTimeMs,
  range,
  placementMode = "gapFit",
  streamKind,
  afterPlacement,
}: MediaDropPlacement): Promise<{
  success: boolean;
  error: string | null;
  clipId?: string | null;
  videoClipId?: string | null;
  audioClipId?: string | null;
}> {
  // [media-debug] timeline diagnosis: every placement enters here.
  console.debug("[media-debug] placeMediaDrop enter", {
    id: upload.id,
    fileName: upload.fileName,
    type: upload.type,
    contentType: (upload as any).contentType ?? null,
    objectUrl: upload.objectUrl,
    nativePath: (upload as any).nativePath ?? null,
    duration: (upload as any).duration ?? null,
    width: (upload as any).width ?? null,
    height: (upload as any).height ?? null,
    fps: (upload as any).fps ?? null,
    targetTrackId: targetTrackId ?? null,
    dropTimeMs: dropTimeMs ?? null,
    range: range ?? null,
    route: upload.type === "video" ? "audio-split" : "direct",
  });
  const existingUploads = engineStore.getState().uploads || [];
  if (!existingUploads.find((candidate) => candidate.id === upload.id)) {
    void dispatchEditorCommand(addUploadCmd(upload));
  }
  const directPlace = async (u: UploadedFile) =>
    addFileToTimeline(u, targetTrackId, dropTimeMs, range, placementMode).then(async (single) => {
      if (single.success && afterPlacement && single.clipId) {
        await afterPlacement([single.clipId]);
      }
      return single;
    });
  // Phase 3 stream restriction: video-only skips companion extraction;
  // audio-only places an audio clip from the same source file.
  const result =
    streamKind === "video" && upload.type === "video"
      ? await directPlace(upload)
      : streamKind === "audio"
        ? await directPlace({ ...upload, type: "audio" } as UploadedFile)
        : upload.type === "video"
          ? await addVideoWithAudioExtraction(upload, targetTrackId, dropTimeMs, range, placementMode, afterPlacement)
          : await directPlace(upload);
  console.debug("[media-debug] placeMediaDrop result", {
    id: upload.id,
    fileName: upload.fileName,
    success: result.success,
    error: (result as any).error ?? null,
    clipId: (result as any).clipId ?? null,
    videoClipId: (result as any).videoClipId ?? null,
    audioClipId: (result as any).audioClipId ?? null,
  });
  return result;
}

/**
 * Resolve the audio track paired with a video track by stable identity
 * (Track.pairedTrackId), creating it when missing. Never derives pairing
 * from track names. The new audio track mirrors the video track's order and
 * sets pairedTrackId on both sides so the pairing persists.
 */
function ensurePairedAudioTrack(
  state: ReturnType<typeof engineStore.getState>,
  videoTrackId?: string
): ReturnType<typeof createTrack> {
  console.log("[ensurePairedAudioTrack] videoTrackId:", videoTrackId?.slice(0,6), "videoTrack:", videoTrackId ? state.tracks[videoTrackId]?.name : "-", "audioTracks:", selectTracksByGroup("audio")(state).map(t=>`${t.name}:${t.pairedTrackId?.slice(0,4) ?? '-'}`).join(", "));
  const existing = videoTrackId ? selectPairedAudioTrack(state, videoTrackId) : null;
  if (existing) {
    console.log("[ensurePairedAudioTrack] reuse paired:", existing.name);
    return existing;
  }

  const audioTracks = selectTracksByGroup("audio")(state);
  const videoTrack = videoTrackId ? state.tracks[videoTrackId] : undefined;

  // Naming: V2 -> A2, etc. If video track has parseable number, try to reuse
  // an existing unpaired audio track with the same number first (e.g. a
  // manually created A2 that hasn't been paired yet). This prevents creating
  // A3 when A2 already exists but is unpaired.
  const videoNum = videoTrack?.name?.match(/^V(\d+)$/i);
  const baseNumber = videoNum ? Number(videoNum[1]) : audioTracks.length + 1;
  if (videoNum) {
    const candidateName = `A${baseNumber}`;
    const existingByName = audioTracks.find((t) => t.name === candidateName && !t.pairedTrackId);
    if (existingByName) {
      if (videoTrack) {
        void dispatchEditorCommand({
          type: "UPDATE_TRACK",
          payload: { trackId: videoTrack.id, pairedTrackId: existingByName.id },
        });
      }
      void dispatchEditorCommand({
        type: "UPDATE_TRACK",
        payload: { trackId: existingByName.id, pairedTrackId: videoTrackId },
      });
      return existingByName;
    }
  }

  const takenNames = new Set(audioTracks.map((t) => t.name));
  let trackNumber = baseNumber;
  while (takenNames.has(`A${trackNumber}`)) trackNumber++;

  // Order new audio track after the last audio track (max + 1) to keep
  // audio lanes contiguous. Don't mirror video order — audio group is
  // ordered independently.
  const maxAudioOrder = audioTracks.reduce((m, t) => Math.max(m, t.order ?? 0), -1);
  const order = maxAudioOrder + 1;

  const newAudioTrack = createTrack("audio", {
    name: `A${trackNumber}`,
    order,
  });
  console.log("[ensurePairedAudioTrack] creating new audio track:", newAudioTrack.name, newAudioTrack.id.slice(0,6), "paired to video", videoTrack?.name);
  void dispatchEditorCommand(addTrack(newAudioTrack));

  // Pair both directions by stable identity.
  if (videoTrack) {
    void dispatchEditorCommand({
      type: "UPDATE_TRACK",
      payload: { trackId: videoTrack.id, pairedTrackId: newAudioTrack.id },
    });
  }
  void dispatchEditorCommand({
    type: "UPDATE_TRACK",
    payload: { trackId: newAudioTrack.id, pairedTrackId: videoTrackId },
  });

  return newAudioTrack;
}

export interface UploadReport {
  uploaded: UploadedFile[];
  failed: Array<{ name: string; reason: string }>;
  summary: { requested: number; uploaded: number; failed: number };
}

export async function handleFileUpload(files: File[]): Promise<UploadReport> {
  const uploaded: UploadedFile[] = [];
  const failed: Array<{ name: string; reason: string }> = [];

  // NATIVE-ONLY IMPORT.
  //
  // Every byte that enters the editor goes through `octavius_ingest_blob_*`:
  // the webview streams the file to the shell in 1 MiB chunks, the shell copies
  // it into project-owned content-addressed storage, ffprobe measures it, and
  // the Rust reducer records the `MediaAsset`. The `objectUrl` we then write is
  // an asset-protocol URL (`http://asset.localhost/…`) pointing at that stored
  // copy — the only `src` `octavius_media::resolve_media_source` can decode.
  //
  // This replaced a parallel browser pipeline that hashed the whole file with
  // WebCrypto, minted a `blob:` URL, and persisted a second copy into OPFS.
  // Two copies, two hashes, two probes, and a `blob:` src the native renderer
  // had to skip (black monitor) — while `editor.tsx` deleted every such clip on
  // reload anyway. There is now one copy and one identity.
  try {
    for (const file of files) {
      try {
        // [media-debug] import diagnosis: what the user picked, byte-for-byte.
        console.debug("[media-debug] import picked file", {
          name: file.name,
          size: file.size,
          type: file.type,
          lastModified: file.lastModified,
          isNativeShell: isNativeShell(),
          directPath: (file as any).path || (file as any).nativePath,
        });

        const directPath = (file as any).path || (file as any).nativePath;
        let imported: import("@/features/editor/bridge/native-media-client").NativeImportResult | null = null;

        // FAST PATH: In Tauri desktop mode, if the file has an on-disk path,
        // import directly via the native backend. Bypasses 1MB chunking and Base64 IPC entirely!
        if (isNativeShell() && typeof directPath === "string" && directPath.length > 0) {
          const { nativeMediaClient } = await import(
            "@/features/editor/bridge/native-media-client"
          );
          imported = await nativeMediaClient.importMedia(directPath);
        } else {
          const { streamFileToNativeStorage } = await import(
            "@/features/editor/bridge/native-ingest"
          );
          imported = await streamFileToNativeStorage(file, file.name);
        }
        if (!imported) throw new Error("The desktop media importer is unavailable");

        // The native import is what registers the media row in the
        // authoritative store, so its id is the one identity both stores agree
        // on. Adopting it here is what stops the file existing twice in the
        // media library.
        const nativeAssetId = imported.id;
        const storedPath = imported.path;
        if (!storedPath) {
          throw new Error("Native import finished without a stored path.");
        }
        const nativeSrc = nativeFileUrl(storedPath);
        // `source_name` is the file the user picked; project storage renamed it
        // to `<hash16>.<ext>` for dedupe. Prefer the original so the panel does
        // not show a hash. Older shells omit it, hence the fallback.
        const displayName = imported.source_name || imported.name || file.name;
        const durationSec =
          typeof imported.duration_ms === "number" ? imported.duration_ms / 1000 : undefined;
        // Real probe values only. `undefined` means "unknown" — never a
        // fabricated 0, which is what made a perfectly good file look broken.
        const width = imported.width ?? undefined;
        const height = imported.height ?? undefined;
        const fps = imported.fps ?? undefined;
        const sizeBytes = imported.size_bytes ?? undefined;

        const upload: UploadedFile = {
          id: nativeAssetId,
          fileName: displayName,
          filePath: storedPath,
          fileSize: sizeBytes ?? 0,
          contentType: imported.mime || file.type || imported.kind,
          type: (imported.kind === "image" || imported.kind === "audio"
            ? imported.kind
            : "video") as UploadedFile["type"],
          objectUrl: nativeSrc,
          nativePath: storedPath,
          file,
          status: "completed",
          progress: 100,
          createdAt: Date.now(),
          duration: durationSec,
          width,
          height,
          fps,
        };

        // Both rows carry the SAME id: the native command already registered the
        // `MediaAsset` in the authoritative store, and this mirror dispatch
        // re-registers the identical row so the TS store can render it. The
        // reducer is idempotent by id, so this is a mirror, not a second entry —
        // the divergence this replaces was two ids (pipeline-local vs native)
        // for one file, which showed up as a duplicate row until reload.
        const mediaAsset: MediaAsset = {
          id: nativeAssetId,
          name: displayName,
          kind: (imported.kind === "image" || imported.kind === "audio"
            ? imported.kind
            : "video") as MediaAsset["kind"],
          duration: durationSec,
          width,
          height,
          fps,
          nativePath: storedPath,
          // F3 step 2: carry the shell-decided storage identity (the reducer
          // replaces by id — omitting these would wipe the native fields).
          ...(imported.storage_mode === "linked"
            ? { storageMode: "linked" as const }
            : imported.storage_mode === "managed"
              ? { storageMode: "managed" as const }
              : {}),
          ...(imported.content_hash
            ? { contentHash: imported.content_hash }
            : {}),
          ...(sizeBytes !== undefined ? { sizeBytes } : {}),
        };
        void dispatchEditorCommand(addMediaAssetCmd(mediaAsset));

        // [media-debug] import diagnosis: the exact rows both stores receive.
        console.debug("[media-debug] import dispatching rows", {
          upload: {
            id: upload.id,
            fileName: upload.fileName,
            filePath: upload.filePath,
            fileSize: upload.fileSize,
            contentType: upload.contentType,
            type: upload.type,
            objectUrl: upload.objectUrl,
            nativePath: upload.nativePath,
            duration: upload.duration,
            width: upload.width,
            height: upload.height,
            fps: (upload as any).fps,
          },
          mediaAsset,
        });
        // Through the facade so the row lands in the authoritative store, not
        // only the local mirror (a local-only dispatch left the media library
        // empty after a reload).
        void dispatchEditorCommand(addUploadCmd(upload));
        uploaded.push(upload);
      } catch (error) {
        // Isolate per-file failures: one bad file must not abort the batch.
        const reason = error instanceof Error ? error.message : String(error);
        console.error(`[media-debug] File import failed for ${file.name}:`, error);
        try {
          const { toast } = await import("sonner");
          toast.error(`Import failed for ${file.name}: ${reason}`);
        } catch {
          // Toast unavailable in headless context
        }
        failed.push({
          name: file.name,
          reason,
        });
      }
    }
  } finally {
    // Nothing to unsubscribe: the browser pipeline's persist event bus is gone.
  }

  return {
    uploaded,
    failed,
    summary: { requested: files.length, uploaded: uploaded.length, failed: failed.length },
  };
}

