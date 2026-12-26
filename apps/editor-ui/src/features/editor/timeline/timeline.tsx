/**
 * timeline.tsx
 *
 * Core timeline coordinator component.
 * Manages timeline layout, selection, keyboard events, playback scrubbing,
 * transition handles, and external clip drop placement.
 */

import React, { useState, useRef, useEffect, useCallback, useMemo } from "react";
import { useTimelineSnap } from "../menu-adoption/timeline-snap";
import PreviewRenderBar from "./preview-render-bar";
import Ruler from "./ruler";
import Playhead from "./playhead";
import TimelineMarkersLayer from "../panels/timeline-markers";
import { PREVIEW_RENDER_IN_TO_OUT_EVENT } from "../hooks/use-preview-render-status";
import {
  selectAllClips, selectSelection, selectDuration, selectOrderedTracks,
  selectNaturalEndMs, selectFps, selectTransitions,
} from "../engine/selectors";
import {
  setSelection, setPlayhead, addClip, removeTrack, updateTransition,
} from "../engine/commands";
import { nativeContentRouter } from "../bridge/native-content-driver";
import { dispatchEditorCommands } from "../bridge/dispatch-facade";
import { nativePersistenceClient } from "../bridge/native-persistence-client";
import { hydrateFromNativeProject } from "../bridge/native-authority-hydrate";
import { isNativeShell } from "../bridge/native-event-bridge";
import { zoomToPixelsPerMs, msToPx, pxToMs } from "../engine/time-scale";
import {
  driveNativeTransport,
  beginNativeSeek,
  finishNativeSeek,
  noteNativeSeek,
  isNativeTransportDriving,
} from "../player/native-transport-driver";
import { noteUserSeekCommitted } from "../player/live-playhead";
import { useRafThrottle } from "../hooks/use-raf-throttle";
import { useShortcut } from "../hooks/use-shortcuts";
import { showEditorNotice } from "../editor-notice";
import { pvWarn } from "../bridge/preview-diag";
import { driveNativeAudio } from "../player/native-audio-driver";
import { getToolCursor } from "../utils/cursors";
import { engineStore, nanoid, getTrackGroup, type Clip, type EditorCommand } from "../engine/engine-core";
import { trackForwardSelection } from "../engine/track-forward-selection";
import { getDragData, setDragData, clearDragData } from "@/components/shared/drag-data";
import { parseJsonRecord, readMediaDragPayload } from "@/components/shared/media-drop-contract";
import { placeMediaDrop } from "@/store/upload-store";
import { setClipboard, getClipboard } from "./clip-clipboard";
import { trackPreviewManager, useTrackPreviewNonPayload } from "./track-preview-manager";
import { useEngineDispatch, useEngineSelector, useEngineZoom } from "../engine/engine-provider";
import { ScrollAwareOverlay } from "./timeline-ruler-overlay";
import { useTimelineScrollSync } from "./timeline-scroll-sync-hook";
import { useTimelineRippleActions } from "./timeline-ripple-actions";
import { TimelineOverlaysLayer } from "./timeline-overlays-layer";
import { TimelineTracksLayer } from "./timeline-tracks-layer";
import { TimelineContextMenuManager } from "./timeline-context-menu-manager";
import { useTimelineClipInteractions } from "./timeline-clip-interactions";
import { useTimelineGeometry } from "./timeline-geometry-hook";
import { TimelineHeaderToolbar } from "./timeline-header-toolbar";
import { TimelineTrackHeadersColumn } from "./timeline-track-headers-column";
import { prepareMediaDrop } from "./timeline-media-drop";
import { pointerMediaDragSession, type MediaPointerDropHit, type MediaDragPayload } from "../drag/pointer-media-drag";
import { timelineScrollSync } from "./scroll-sync";
import { TRACK_LABEL_WIDTH, resolveLiveTrackInfo } from "./timeline-drop-helpers";
import { handleSpecialDrop } from "./timeline-drag-manager";
import {
  PREVIEW_TRACK_ID,
  computeNewVideoTrackIdentity,
  computeNewAudioTrackIdentity,
  resolveDropDestination,
  deriveFileTypeGroup,
} from "./new-track-drop-resolver";
import { useTimelineDragSession } from "./timeline-drag-session";
import { useAudioRangeGesture } from "./audio-range-gesture";
import { AudioRangeOverlay } from "./audio-range-overlay";
import { useAudioEditorTool, useAudioEditorViewMode, useAudioEditorSnapEnabled, audioEditorStore } from "../panels/audio-workspace/audio-editor-store";

function getDragPayload(e: React.DragEvent): Record<string, any> | null {
  const shared = getDragData();
  const media = readMediaDragPayload(e.dataTransfer, shared);
  if (media) { setDragData(media as Record<string, any>); return media as unknown as Record<string, any>; }
  const parsed = parseJsonRecord(e.dataTransfer.getData("text/plain"));
  if (parsed) { setDragData(parsed as Record<string, any>); return parsed as unknown as Record<string, any>; }
  return shared;
}

export interface TimelineProps {
  audioOnly?: boolean;
}

const Timeline: React.FC<TimelineProps> = ({ audioOnly = false }) => {
  const dispatch = useEngineDispatch();
  const audioToolSel = useAudioEditorTool();
  const audioViewModeSel = useAudioEditorViewMode();
  const audioTool = audioOnly ? audioToolSel : null;
  const audioViewMode = audioOnly ? audioViewModeSel : null;
  const rawTracks = useEngineSelector(selectOrderedTracks);
  const tracks = useMemo(() => {
    if (!audioOnly) return rawTracks;
    return rawTracks.filter((t: any) => getTrackGroup(t) === "audio");
  }, [rawTracks, audioOnly]);
  const clips = useEngineSelector(selectAllClips);
  const transitions = useEngineSelector(selectTransitions);
  const selection = useEngineSelector(selectSelection);
  const zoom = useEngineZoom();
  const sequenceDuration = useEngineSelector(selectDuration);
  const fps = useEngineSelector(selectFps) || 30;
  const activeTool = useEngineSelector((s: any) => s.ui?.activeTool ?? "select");
  const markIn = useEngineSelector((s: any) => s.ui?.markIn ?? null);
  const markOut = useEngineSelector((s: any) => s.ui?.markOut ?? null);
  const naturalEndMs = useEngineSelector(selectNaturalEndMs);

  // ONE snap authority in the Audio Workspace: the toolbar's magnet writes
  // audio-editor-store.snapEnabled, which both the range-select gesture and
  // clip dragging read. Video mode keeps its own local snap flag.
  const audioSnapEnabled = useAudioEditorSnapEnabled();
  const [localSnapEnabled, setLocalSnapEnabled] = useTimelineSnap();
  const snapEnabled = audioOnly ? audioSnapEnabled : localSnapEnabled;
  const setSnapEnabled = audioOnly
    ? (v: boolean | ((prev: boolean) => boolean)) =>
        audioEditorStore.setSnapEnabled(typeof v === "function" ? v(audioEditorStore.getState().snapEnabled) : v)
    : setLocalSnapEnabled;
  const [showRulers, setShowRulers] = useState(true);
  // TRK-DETECT: seed the audio lane height in audio-only mode so render,
  // geometry totals and hit-testing all read one initialized map instead
  // of falling back to divergent defaults (64 render vs 36 detection).
  const [segmentHeights, setSegmentHeights] = useState<Record<string, number>>(() => {
    const initial: Record<string, number> = {};
    if (audioOnly) initial.audio = 64;
    return initial;
  });
  const [hoveredTrackId, setHoveredTrackId] = useState<string | null>(null);
  const [isDragOver, setIsDragOver] = useState(false);
  const [, setDropError] = useState<string | null>(null);
  const [clipContextMenu, setClipContextMenu] = useState<{ x: number; y: number; clipId: string; clipName: string; clipType: string; isEnabled: boolean; isLocked: boolean; isLinked: boolean } | null>(null);
  const [, forceClipboardTick] = useState(0);

  const timelineRef = useRef<HTMLDivElement | null>(null);
  const timelineContentRef = useRef<HTMLDivElement | null>(null);
  const trackHeadersRef = useRef<HTMLDivElement | null>(null);
  const clipByIdRef = useRef<Map<string, Clip>>(new Map());
  const panLastXRef = useRef<number | null>(null);
  const panPendingDeltaRef = useRef(0);
  const panFlushRafRef = useRef<number | null>(null);

  // Non-payload subscription — per-pixel drag movement no longer repaints
  // the whole timeline; only the strip lane and in-lane ghost self-subscribe.
  const previewState = useTrackPreviewNonPayload();
  const pixelsPerMs = zoomToPixelsPerMs(zoom);
  const getTrackHeight = useCallback((group: string) => segmentHeights[group] ?? (audioOnly ? 64 : 36), [segmentHeights, audioOnly]);

  const geometry = useTimelineGeometry({ tracks, clips, segmentHeights, getTrackHeight, previewState, naturalEndMs, sequenceDuration, pixelsPerMs });
  const { displayTracks, timelineInnerHeight, trackPositions, trackInfoById, clipById, timelineWidth } = geometry;

  const drag = useTimelineDragSession({
    pixelsPerMs,
    snapEnabled,
    tracks,
    segmentHeights,
    timelineRef,
    previewState,
    displayTracks,
  });

  useTimelineScrollSync({ timelineRef, trackHeadersRef, zoom, tracks, segmentHeights });
  const { ripplePreview, rippleProject, doRipple, handleRippleConfirm, handleRippleCancel } =
    useTimelineRippleActions({ dispatch, selection: selection as string[] });

  clipByIdRef.current = clipById;

  useEffect(() => {
    const handleToggleRulers = (e: CustomEvent) => setShowRulers(e.detail);
    window.addEventListener("toggle-rulers", handleToggleRulers as EventListener);
    return () => window.removeEventListener("toggle-rulers", handleToggleRulers as EventListener);
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Enter" || e.repeat || e.shiftKey || e.ctrlKey || e.altKey || e.metaKey) return;
      const active = document.activeElement;
      const tag = (active?.tagName ?? "").toLowerCase();
      if (active && active !== document.body && (tag === "input" || tag === "textarea" || tag === "button" || tag === "select" || (active as HTMLElement).isContentEditable)) return;
      const state = engineStore.getState();
      const markIn = state.ui?.markIn ?? null;
      const markOut = state.ui?.markOut ?? null;
      e.preventDefault();
      const hasMarks = markIn != null || markOut != null;
      let detail: { fromMs?: number; toMs?: number } = {};
      if (markIn != null && markOut != null) {
        detail = { fromMs: Math.min(markIn, markOut), toMs: Math.max(markIn, markOut) };
      } else if (markIn != null) {
        detail = { fromMs: markIn };
      } else if (markOut != null) {
        detail = { toMs: markOut };
      }
      window.dispatchEvent(new CustomEvent(PREVIEW_RENDER_IN_TO_OUT_EVENT, { detail }));
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const handleCopy = useCallback(() => {
    const cid = clipContextMenu?.clipId;
    setClipContextMenu(null);
    const ids = (selection && selection.length > 0 ? selection : cid ? [cid] : []) as string[];
    const state = engineStore.getState();
    const toCopy = ids.map((id) => state.clips[id]).filter(Boolean) as Clip[];
    if (toCopy.length === 0) return;
    setClipboard(toCopy);
    void nativeContentRouter.copyToClipboard(toCopy.map((c) => c.id)).catch((err) => console.error("[timeline] copy failed", err));
    forceClipboardTick((v) => v + 1);
  }, [clipContextMenu, selection]);

  const handlePaste = useCallback(() => {
    setClipContextMenu(null);
    if (isNativeShell()) {
      void (async () => {
        try {
          const playhead = engineStore.getState().ui?.playheadTime ?? 0;
          const pasted = await nativeContentRouter.pasteFromClipboard(playhead);
          if (pasted === null) { pasteTimelineLocally(); return; }
          if (!pasted) return;
          const project = await nativePersistenceClient.getProject();
          if (!project) return;
          await hydrateFromNativeProject(project);
        } catch { pasteTimelineLocally(); }
      })();
      return;
    }
    pasteTimelineLocally();
  }, []);

  const pasteTimelineLocally = useCallback(() => {
    const buffered = getClipboard();
    if (!buffered || buffered.length === 0) return;
    // D25: paste is all-or-nothing. Applying it clip-by-clip let unlocked
    // destinations paste while locked ones were refused - a partial paste the
    // user never asked for. The native paste path (pasteFromClipboard) refuses
    // the same way: one locked destination blocks the whole operation.
    const tracksNow = engineStore.getState().tracks;
    if (buffered.some((c) => tracksNow[c.trackId]?.locked === true)) {
      showEditorNotice("Paste blocked: a destination track is locked.");
      return;
    }
    const playhead = engineStore.getState().ui?.playheadTime ?? 0;
    const minFrom = Math.min(...buffered.map((c) => c.display.from));
    const newIds: string[] = [];
    const nativeCmds: EditorCommand[] = [];
    for (const src of buffered) {
      const newId = nanoid();
      const newFrom = Math.max(0, src.display.from + (playhead - minFrom));
      const dur = src.display.to - src.display.from;
      const newTo = newFrom + dur;
      const clip: Clip = { ...JSON.parse(JSON.stringify(src)), id: newId, display: { from: newFrom, to: newTo }, linkGroupId: undefined as any } as Clip;
      const cmd = addClip(clip, src.trackId);
      nativeCmds.push(cmd);
      newIds.push(newId);
    }
    const selectCmd = newIds.length ? setSelection(newIds) : null;
    if (selectCmd) nativeCmds.push(selectCmd);
    // The local grouping is synchronous. Native application uses one fenced
    // batch, so a failed paste cannot cancel another control's edits.
    const before = engineStore.captureForBatch();
    engineStore.beginBatch();
    try {
      const applied = dispatchEditorCommands(nativeCmds);
      engineStore.endBatch("Paste clips");
      void applied;
    } catch (error) {
      engineStore.cancelBatch(before);
      console.error("[timeline] paste failed", error);
    }
  }, []);

  const handleCut = useCallback(() => {
    const cid = clipContextMenu?.clipId;
    const ids = (selection && selection.length > 0 ? selection : cid ? [cid] : []) as string[];
    const state = engineStore.getState();
    const toCopy = ids.map((id) => state.clips[id]).filter(Boolean) as Clip[];
    if (toCopy.length === 0) { setClipContextMenu(null); return; }
    setClipboard(toCopy);
    void nativeContentRouter.copyToClipboard(toCopy.map((c) => c.id)).catch((err) => console.error("[timeline] cut failed", err));
    forceClipboardTick((v) => v + 1);
    setClipContextMenu(null);
    dispatch({ type: "DELETE_CLIP", payload: { clipIds: ids } });
  }, [clipContextMenu, selection, dispatch]);

  // D2: the Edit menu advertised Copy/Cut/Paste but no keyboard shortcut was
  // registered, so Ctrl+C/V/X did nothing on the timeline. They bind to the
  // SAME handlers the context menu uses (selection-aware, native-clipboard
  // aware), so the two entry points cannot drift apart.
  useShortcut("mod+c", () => handleCopy(), { description: "Copy clips" });
  useShortcut("mod+x", () => handleCut(), { description: "Cut clips" });
  useShortcut("mod+v", () => handlePaste(), { description: "Paste clips" });

  const { beginRangeDrag, selectEntireClip } = useAudioRangeGesture({ pixelsPerMs, dispatch });

  const {
    razorHover,
    handleClipClickFor, handleClipMouseDownFor, handleClipMouseMoveFor, handleClipMouseLeaveStable, handleTrimStartFor, handleEmptyContextMenu,
  } = useTimelineClipInteractions({
    activeTool, pixelsPerMs, fps, getTrackHeight, dispatch, setClipContextMenu,
    beginClipDrag: drag.beginClipDrag, clipByIdRef,
    audioToolOverride: audioTool,
    beginRangeDrag,
  });

  const handleClipDoubleClickFor = useCallback(
    (e: React.MouseEvent, clipId: string) => {
      if (!audioTool) return;
      e.preventDefault();
      e.stopPropagation();
      selectEntireClip(clipId);
    },
    [audioTool, selectEntireClip],
  );

  const runPanFlush = useCallback(() => {
    panFlushRafRef.current = null;
    const delta = panPendingDeltaRef.current;
    panPendingDeltaRef.current = 0;
    panLastXRef.current = null;
    if (delta === 0) return;
    const el = timelineRef.current;
    if (!el) return;
    const next = Math.max(0, el.scrollLeft - delta);
    el.scrollLeft = next;
    timelineScrollSync.set(el.scrollLeft);
  }, []);

  const closeDragBatch = useCallback(() => {
    // Clip drags own their own batch inside the drag session; this only
    // flushes the pan accumulator when the pointer is released.
    if (panFlushRafRef.current !== null) { cancelAnimationFrame(panFlushRafRef.current); panFlushRafRef.current = null; }
    runPanFlush();
  }, [runPanFlush]);

  const handleMouseUp = useCallback(() => {
    closeDragBatch();
  }, [closeDragBatch]);

  const handleMouseMove = useCallback((e: React.MouseEvent) => {
    if (activeTool === "hand" && e.buttons === 1) {
      if (panLastXRef.current !== null) {
        panPendingDeltaRef.current += e.clientX - panLastXRef.current;
        if (panFlushRafRef.current === null) panFlushRafRef.current = requestAnimationFrame(runPanFlush);
      }
      panLastXRef.current = e.clientX;
    }
  }, [activeTool, runPanFlush]);

  /**
   * Explicit seek contract: only the timeline's seek surfaces move the playhead.
   *  - The [data-timeline-seek-surface] (track-lane background): press to seek,
   *    drag to scrub; release resumes playback when it was playing.
   * Toolbar icons, track headers, zoom controls, scrollbars and other chrome
   * inside the surface are excluded — the seek never starts on them.
   */
  const SEEK_EXCLUSION =
    'button, [role="button"], input, select, a, [data-no-seek], [data-timeline-chrome], .track-header, .clip, [draggable="true"]';

  const laneSeekRef = useRef(false);
  const laneSeekLastXRef = useRef(0);

  /**
   * Seek math shared by press / drag / release: pointer position → playhead ms.
   * Mirrors the ruler exactly (same left edge, same live scrollLeft read):
   * pointer x is measured against the scroll container, plus its scrollLeft.
   * No label-gutter subtraction — the label column is outside this area.
   */
  const laneTimeFromClientX = useCallback(
    (clientX: number): number => {
      const container = timelineRef.current;
      if (!container) return 0;
      const rect = container.getBoundingClientRect();
      const x = clientX - rect.left + container.scrollLeft;
      const state = engineStore.getState();
      const d1 = Number(selectNaturalEndMs(state));
      const d2 = Number(selectDuration(state));
      const endMs = Math.max(Number.isFinite(d1) ? d1 : 0, Number.isFinite(d2) ? d2 : 0);
      const t = pxToMs(x, pixelsPerMs);
      return Math.max(0, endMs > 0 ? Math.min(endMs, t) : t);
    },
    [pixelsPerMs],
  );

  /**
   * Synchronous seek: engine playhead + native transport (drives frame pull).
   * Bridge calls are fire-and-forget but rejection-safe — a native call whose
   * callback was dropped by a shell reload rejects after its bound (60s), and
   * that must never surface as an unhandled rejection in the console.
   */
  const performLaneSeek = useCallback(
    (clientX: number) => {
      const timeMs = laneTimeFromClientX(clientX);
      dispatch(setPlayhead(timeMs));
      driveNativeTransport({ type: "seek", timeMs, origin: "timelineClick" }).catch((err) =>
        pvWarn(`lane seek (playback): ${String(err)}`),
      );
      // No per-frame audio seek: the release commit drives the audio seek.
      // Audio RPCs at rAF cadence saturate the native audio session on fast drags.
      noteNativeSeek();
    },
    [dispatch, laneTimeFromClientX],
  );

  const throttledLaneSeek = useRafThrottle(
    useCallback(
      (clientX: number) => {
        if (!laneSeekRef.current) return; // drag ended — drop stale sample
        performLaneSeek(clientX);
      },
      [performLaneSeek],
    ),
  );

  const seekLaneExclusionCheck = useCallback((target: HTMLElement): boolean => {
    if (!target.closest("[data-timeline-seek-surface]")) return false;
    return !target.closest(SEEK_EXCLUSION);
  }, []);

  const handleLaneSeekPointerDown = useCallback(
    (e: React.PointerEvent) => {
      if (e.button !== 0) return;
      if (activeTool === "hand") return; // the hand tool owns left-drag (pan)
      const target = e.target as HTMLElement;
      if (!seekLaneExclusionCheck(target)) return;
      laneSeekRef.current = true;
      laneSeekLastXRef.current = e.clientX;
      noteUserSeekCommitted();
      try {
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      } catch {
        /* noop */
      }
      // wasPlaying state captured by beginNativeSeek() for release resume
      const wasPlaying = isNativeTransportDriving();
      beginNativeSeek(); // holds playback state; release resumes it if it was playing
      performLaneSeek(e.clientX);
    },
    [activeTool, performLaneSeek, seekLaneExclusionCheck],
  );

  const handleLaneSeekPointerMove = useCallback(
    (e: React.PointerEvent) => {
      if (!laneSeekRef.current) return;
      laneSeekLastXRef.current = e.clientX;
      throttledLaneSeek(e.clientX);
    },
    [throttledLaneSeek],
  );

  const finishLaneSeek = useCallback(
    (e: React.PointerEvent) => {
      if (!laneSeekRef.current) return;
      laneSeekRef.current = false;
      try {
        (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
      } catch {
        /* noop */
      }
      // Commit the exact release position synchronously — the throttle may
      // still hold an older sample.
      const releaseTime = laneTimeFromClientX(e.clientX);
      performLaneSeek(e.clientX);
      noteUserSeekCommitted();
      driveNativeAudio({ type: "seek", timeMs: releaseTime }).catch((err) =>
        pvWarn(`lane seek (audio): ${String(err)}`),
      );
      const { resume } = finishNativeSeek();
      if (resume && isNativeTransportDriving()) {
        driveNativeTransport({ type: "play" }).catch((err) =>
          pvWarn(`lane seek resume (playback): ${String(err)}`),
        );
        driveNativeAudio({ type: "play" }).catch((err) =>
          pvWarn(`lane seek resume (audio): ${String(err)}`),
        );
      }
      if (activeTool === "select") dispatch(setSelection([]));
      else if (activeTool === "trackSelect") {
        void (async () => {
          const ids = await trackForwardSelection(engineStore.getState(), { originTimeMs: releaseTime, allTracks: true });
          if (ids.length > 0) dispatch(setSelection(ids));
        })();
      }
    },
    [activeTool, dispatch, laneTimeFromClientX, performLaneSeek],
  );

  const handleDrop = useCallback(async (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragOver(false);
    setHoveredTrackId(null);
    const dragData = getDragPayload(e);
    if (!dragData) return;
    const handled = handleSpecialDrop(e, dragData, pixelsPerMs, hoveredTrackId, dispatch, setDropError);
    if (handled) return;
    const { mockUpload, effectiveTargetTrackId, sourceRange, dropTimeMs, createdPreviewTrackId, streamKind } =
      prepareMediaDrop({ e, dragData, tracks, displayTracks, segmentHeights, pixelsPerMs, previewState, timelineContentRef, dispatch, setDropError, snapEnabled });
    if (!mockUpload) {
      if (createdPreviewTrackId) dispatch(removeTrack(createdPreviewTrackId));
      return;
    }
    const result = await placeMediaDrop({
      upload: mockUpload,
      targetTrackId: effectiveTargetTrackId || undefined,
      dropTimeMs,
      range: sourceRange,
      streamKind,
    });
    if (previewState.active || previewState.collapsing) trackPreviewManager.commit();
    if (!result.success) {
      if (createdPreviewTrackId) dispatch(removeTrack(createdPreviewTrackId));
      setDropError(result.error);
    }
    clearDragData();
  }, [hoveredTrackId, tracks, displayTracks, segmentHeights, pixelsPerMs, previewState, dispatch]);

  // Project/source panels start media drags with pointer events (not HTML5
  // dragstart), so the timeline must expose itself as a pointer drop target.
  // The synthetic DragEvent feeds the same handleDrop path used by native
  // HTML5 drops, keeping placement/preview behaviour identical.
  // Preview activation for media drags over the timeline — the ghost lane
  // appears above the top video lane (Premiere-style) and carries the payload
  // name + drop hairline. Used by both the pointer-media-drag path and the
  // HTML5 dragover path (which can only read coordinates, so the payload
  // comes from the shared drag-data store).
  const activateMediaDropPreview = useCallback(
    (clientX: number, clientY: number, hitTrackId: string | null, payload: Record<string, any> | null, source: "internal" | "external" = "internal") => {
      if (!payload || payload.kind !== "media") return null;
      const fileType = String(payload.type ?? payload.fileType ?? payload.mediaType ?? "video");
      const fileGroup = deriveFileTypeGroup(fileType);
      const state = engineStore.getState();
      const trackList = Object.values(state.tracks);
      // New-track ask appears ONLY in the push-towards-the-boundary sliver —
      // everywhere over a real lane (or away from the edge) it stays hidden.
      const rect = timelineRef.current?.getBoundingClientRect();
      const relY = rect
        ? clientY - rect.top + (timelineRef.current?.scrollTop ?? 0)
        : null;
      // PRA-05 D2: hover uses the SAME authoritative resolver as the final
      // drop (prepareMediaDrop), over real tracks only — the preview strip
      // is an overlay now and never participates in destination geometry.
      const destination = resolveDropDestination({
        fileGroup,
        hitTrackId: hitTrackId === PREVIEW_TRACK_ID ? null : hitTrackId,
        relativeY: relY,
        tracks: trackList,
        segmentHeights,
      });
      const zone = destination.kind === "new-track" ? destination.group : null;
      if (zone) trackPreviewManager.setAffordance(zone);
      else trackPreviewManager.clearAffordance();
      // The strip is now a pointer-events-none overlay (PRA-05): it can
      // never be the element hit-test result. "Over the virtual lane"
      // means the authoritative resolver placed the pointer in the
      // external new-track band — the same computation the drop commits.
      const overVirtualLane = destination.kind === "new-track";

      const durRaw = payload.durationMs ?? payload.duration;
      const durationMs = typeof durRaw === "number" && Number.isFinite(durRaw) ? durRaw : 5000;
      const contentRect = timelineContentRef.current?.getBoundingClientRect();
      const dropX = contentRect ? clientX - contentRect.left : 0;
      const dropTimeMs = dropX > 0 ? pxToMs(dropX, pixelsPerMs) : 0;

      // Track creation arms ONLY while the pointer is over the new-track
      // affordance lane itself — never from hovering a real lane, a clip on
      // it, or arbitrary whitespace. Merely dragging (not targeting the
      // strip) places the media on a lane without creating a track. The
      // payload mirror always runs so the in-lane drop shadow on real lanes
      // has fresh name/duration/x geometry.
      if ((fileGroup === "video" || fileGroup === "audio") && !overVirtualLane && previewState.active) {
        trackPreviewManager.collapse();
      }
      if (overVirtualLane && fileGroup === "video") {
        if (!previewState.active) {
          trackPreviewManager.show(computeNewVideoTrackIdentity(trackList), source, "video");
        }
        trackPreviewManager.updatePayload({
          name: String(payload.name ?? "Media"),
          type: fileType,
          durationMs,
          timeMs: dropTimeMs,
          widthPx: durationMs * pixelsPerMs,
          x: msToPx(dropTimeMs, pixelsPerMs),
        });
        return dropTimeMs;
      }
      if (overVirtualLane && fileGroup === "audio") {
        if (!previewState.active) {
          trackPreviewManager.show(computeNewAudioTrackIdentity(trackList), source, "audio");
        }
        trackPreviewManager.updatePayload({
          name: String(payload.name ?? "Media"),
          type: fileType,
          durationMs,
          timeMs: dropTimeMs,
          widthPx: durationMs * pixelsPerMs,
          x: msToPx(dropTimeMs, pixelsPerMs),
        });
        return dropTimeMs;
      }
      if (fileGroup === "video" || fileGroup === "audio") {
        trackPreviewManager.updatePayload({
          name: String(payload.name ?? "Media"),
          type: fileType,
          durationMs,
          timeMs: dropTimeMs,
          widthPx: durationMs * pixelsPerMs,
          x: msToPx(dropTimeMs, pixelsPerMs),
        });
      }
      return dropTimeMs;
    },
    [pixelsPerMs, previewState.active, timelineContentRef, timelineRef],
  );

  const dispatchPointerMediaEvent = useCallback((kind: "over" | "drop", hit: MediaPointerDropHit, payload: MediaDragPayload) => {
    const timelineElement = timelineRef.current;
    if (!timelineElement) return;
    const serialized = JSON.stringify(payload);
    const targetElement =
      typeof document === "undefined" ? null : document.elementFromPoint(hit.x, hit.y);
    const synthetic = {
      preventDefault: () => undefined,
      stopPropagation: () => undefined,
      clientX: hit.x,
      clientY: hit.y,
      target: targetElement,
      currentTarget: timelineElement,
      dataTransfer: {
        getData: (format: string) =>
          format === "application/x-octavius-media" || format === "text/plain" ? serialized : "",
        dropEffect: "copy",
        files: [] as unknown as FileList,
      },
    } as unknown as React.DragEvent;
    if (kind === "over") {
      setIsDragOver(true);
      // PRA-05 D2: hover hit source = the SAME resolveLiveTrackInfo the
      // final drop uses (element hit-test, then geometry fallback), so
      // the previewed destination and the committed destination cannot
      // diverge — including drops over clip elements, where the raw
      // element hit misses the lane. The strip is an overlay and never
      // a hit source.
      const geoTrackId =
        resolveLiveTrackInfo(
          hit.y,
          targetElement,
          timelineElement,
          engineStore.getState().tracks,
          displayTracks,
          segmentHeights,
        )?.trackId ?? null;
      const effectiveTrackId =
        hit.trackId && hit.trackId !== PREVIEW_TRACK_ID
          ? hit.trackId
          : geoTrackId ?? hit.trackId;
      setHoveredTrackId(effectiveTrackId === PREVIEW_TRACK_ID ? null : effectiveTrackId);
      activateMediaDropPreview(hit.x, hit.y, effectiveTrackId, payload as unknown as Record<string, any>);
      return;
    }
    void handleDrop(synthetic);
    setHoveredTrackId(null);
    trackPreviewManager.clearAffordance();
  }, [handleDrop, activateMediaDropPreview, displayTracks, segmentHeights]);

  useEffect(() => pointerMediaDragSession.registerTarget({
    id: "timeline-pointer-media",
    kind: "timeline",
    canAccept: () => true,
    onHover: (hit, payload) => dispatchPointerMediaEvent("over", hit, payload),
    onLeave: () => {
      setIsDragOver(false);
      setHoveredTrackId(null);
      setDropError(null);
      if (previewState.active) trackPreviewManager.collapse();
      trackPreviewManager.clearAffordance();
    },
    onDrop: (hit, payload) => dispatchPointerMediaEvent("drop", hit, payload),
  }), [dispatchPointerMediaEvent, previewState.active]);

  return (
    <div className="flex flex-col h-full w-full bg-[#101114]" style={{ minWidth: 0, maxWidth: "100%", cursor: getToolCursor(activeTool) }} onMouseMove={handleMouseMove} onMouseUp={handleMouseUp}>
      {!audioOnly && (
        <TimelineHeaderToolbar snapEnabled={snapEnabled} setSnapEnabled={setSnapEnabled} onAddMarker={() => dispatch({ type: "ADD_MARKER", payload: { marker: { id: nanoid(), timeMs: engineStore.getState().ui?.playheadTime ?? 0, label: `Marker ${Date.now()}`, color: "color4", type: "sequence" } } })} />
      )}
      <div className="flex flex-1 min-h-0 overflow-hidden">
        <TimelineTrackHeadersColumn showRulers={showRulers} hideTimecode={audioOnly} minSegmentHeight={audioOnly ? 64 : 24} trackHeadersRef={trackHeadersRef} displayTracks={displayTracks} segmentHeights={segmentHeights} setSegmentHeights={setSegmentHeights} timelineInnerHeight={timelineInnerHeight} previewState={previewState} />
        <div className="flex-1 min-w-0 flex flex-col relative">
          <div className="absolute inset-0 pointer-events-none z-30" aria-hidden="true" style={{ overflow: "hidden" }}>
            <ScrollAwareOverlay child={(sl) => <Playhead scrollLeft={sl} pixelsPerMs={pixelsPerMs} overlayMode />} />
          </div>
          <ScrollAwareOverlay child={(sl) => <Ruler scrollLeft={sl} trackLabelWidth={0} visible={showRulers} scrollContainerRef={timelineRef as unknown as React.RefObject<HTMLDivElement>}><TimelineMarkersLayer scrollLeft={sl} /></Ruler>} />
          <PreviewRenderBar scrollContainerRef={timelineRef as unknown as React.RefObject<HTMLDivElement>} pixelsPerMs={pixelsPerMs} fps={fps} durationMs={sequenceDuration} />
          <div ref={timelineRef} className="flex-1 min-w-0 overflow-auto relative" data-timeline onDragOver={(e) => {
            e.preventDefault();
            const payload = getDragData() as Record<string, any> | null;
            if (e.clientX && e.clientY) {
              const hit = resolveLiveTrackInfo(e.clientY, e.target, timelineRef.current ?? (e.currentTarget as HTMLElement), engineStore.getState().tracks, displayTracks, segmentHeights);
              const trackHit = hit?.trackId ?? null;
              const laneHit = trackHit === PREVIEW_TRACK_ID ? null : trackHit;
              setHoveredTrackId(laneHit);
              activateMediaDropPreview(e.clientX, e.clientY, trackHit, payload, "external");
            }
            setIsDragOver(true);
          }} onDragLeave={() => { setIsDragOver(false); setHoveredTrackId(null); if (previewState.active) trackPreviewManager.collapse(); trackPreviewManager.clearAffordance(); }} onDrop={(e) => { setHoveredTrackId(null); trackPreviewManager.clearAffordance(); handleDrop(e); }}>
            <div
            className={`flex-1 relative bg-[#0B0B0E] min-h-full h-full ${isDragOver ? "bg-primary/5 ring-2 ring-primary/30" : ""}`}
            data-timeline-seek-surface
            onPointerDown={handleLaneSeekPointerDown}
            onPointerMove={handleLaneSeekPointerMove}
            onPointerUp={finishLaneSeek}
            onPointerCancel={finishLaneSeek}
            onContextMenu={handleEmptyContextMenu}
          >
              <div ref={timelineContentRef} data-timeline-content className="relative" style={{ width: timelineWidth, minWidth: "100%", minHeight: timelineInnerHeight, position: "relative" }}>
                <TimelineTracksLayer scrollContainerRef={timelineRef} displayTracks={displayTracks} tracks={tracks} segmentHeights={segmentHeights} getTrackHeight={getTrackHeight} hoveredTrackId={hoveredTrackId} dropError={null} previewState={previewState} clips={clips} trackInfoById={trackInfoById} trackPositions={trackPositions} pixelsPerMs={pixelsPerMs} selectedIdSet={new Set(selection)} isDraggingClip={drag.isDraggingClip} dragClipId={drag.dragClipId} snapBoundaryClipId={drag.snapBoundaryClipId} activeTool={activeTool} audioTool={audioTool} audioViewMode={audioViewMode} handleClipDoubleClickFor={audioTool ? handleClipDoubleClickFor : undefined} handleClipClickFor={handleClipClickFor} handleClipMouseDownFor={handleClipMouseDownFor} handleClipMouseMoveFor={handleClipMouseMoveFor} handleClipMouseLeaveStable={handleClipMouseLeaveStable} handleTrimStartFor={handleTrimStartFor} />
                {transitions.map((t: any) => {
                  const outClip = clipById.get(t.outgoingClipId);
                  if (!outClip) return null;
                  const trackTop = trackPositions.get(outClip.trackId);
                  if (trackTop === undefined) return null;
                  const clipHeight = trackInfoById.get(outClip.trackId)?.height ?? 36;
                  const visualWidth = Math.max(t.durationMs * pixelsPerMs, 8);
                  const cutPx = outClip.display.to * pixelsPerMs;
                  const transLeft = t.alignment === "center" ? cutPx - visualWidth / 2 : t.alignment === "start" ? cutPx : cutPx - visualWidth;
                  return (
                    <div key={`transition-${t.id}`} data-no-seek className="absolute z-10 cursor-pointer select-none" style={{ left: `${transLeft}px`, width: `${visualWidth}px`, top: `${trackTop + clipHeight * 0.2}px`, height: `${clipHeight * 0.6}px`, borderWidth: selection.includes(t.id) ? "2px" : "1px", borderStyle: "solid", borderColor: selection.includes(t.id) ? "rgba(255,255,255,0.9)" : "rgba(245,158,11,0.6)" }} onClick={(e) => { e.stopPropagation(); dispatch(setSelection([t.id])); }}>
                      <div className="w-full h-full rounded-sm flex flex-col items-center justify-center text-[8px] font-medium truncate px-1 gap-px bg-white/60 text-gray-900">{t.kind}</div>
                      <div className="absolute left-0 top-0 w-1 h-full cursor-ew-resize hover:bg-amber-400/50 rounded-l-sm" onMouseDown={(e) => {
                        e.stopPropagation();
                        const startX = e.clientX, startDur = t.durationMs;
                        engineStore.beginBatch();
                        void nativeContentRouter.batchBegin().catch((err: unknown) => console.error("[timeline] batch begin failed", err));
                        const onMove = (me: MouseEvent) => dispatch(updateTransition(t.id, { durationMs: Math.max(100, startDur + (me.clientX - startX) / pixelsPerMs) }));
                        const onUp = () => { window.removeEventListener("mousemove", onMove); window.removeEventListener("mouseup", onUp); engineStore.endBatch("Resize transition"); void nativeContentRouter.batchEnd().catch((err: unknown) => console.error("[timeline] batch end failed", err)); };
                        window.addEventListener("mousemove", onMove); window.addEventListener("mouseup", onUp);
                      }} />
                      <div className="absolute right-0 top-0 w-1 h-full cursor-ew-resize hover:bg-amber-400/50 rounded-r-sm" onMouseDown={(e) => {
                        e.stopPropagation();
                        const startX = e.clientX, startDur = t.durationMs;
                        engineStore.beginBatch();
                        void nativeContentRouter.batchBegin().catch((err: unknown) => console.error("[timeline] batch begin failed", err));
                        const onMove = (me: MouseEvent) => dispatch(updateTransition(t.id, { durationMs: Math.max(100, startDur - (me.clientX - startX) / pixelsPerMs) }));
                        const onUp = () => { window.removeEventListener("mousemove", onMove); window.removeEventListener("mouseup", onUp); engineStore.endBatch("Resize transition"); void nativeContentRouter.batchEnd().catch((err: unknown) => console.error("[timeline] batch end failed", err)); };
                        window.addEventListener("mousemove", onMove); window.addEventListener("mouseup", onUp);
                      }} />
                    </div>
                  );
                })}
                <TimelineOverlaysLayer markIn={markIn} markOut={markOut} pixelsPerMs={pixelsPerMs} dragGhost={{ x: 0, y: 0, width: 0, height: 36, visible: false }} razorHover={razorHover} ripplePreview={ripplePreview} />
                {audioTool && (
                  <AudioRangeOverlay pixelsPerMs={pixelsPerMs} trackPositions={trackPositions} trackInfoById={trackInfoById} />
                )}
              </div>
              <TimelineContextMenuManager clipContextMenu={clipContextMenu} setClipContextMenu={setClipContextMenu} selection={selection as string[]} handleCut={handleCut} handleCopy={handleCopy} handlePaste={handlePaste} doRipple={doRipple} clipById={clipById} dispatch={dispatch} ripplePreview={ripplePreview} rippleProject={rippleProject} handleRippleCancel={handleRippleCancel} handleRippleConfirm={handleRippleConfirm} />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};

export default Timeline;
