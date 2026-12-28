/**
 * timeline-clip-interactions.ts
 *
 * Implements clip click selection, context menu triggering, razor cut hover flush,
 * and clip drag initialization.
 */

import React, { useState, useRef, useCallback, useEffect } from "react";
import {
  engineStore,
  getLinkedClipIds,
  getTrackGroup,
  type Clip,
} from "../engine/engine-core";
import { setSelection } from "../engine/commands";
import { requestTimelineSplit } from "./timeline-split-request";
import { trackForwardSelection } from "../engine/track-forward-selection";
import { startClipTrimDrag } from "./timeline-trim-handler";
import { selectionAfterClipClick, toggleLinkedSelection } from "./clip-selection";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";

interface ClipInteractionsParams {
  activeTool: string;
  pixelsPerMs: number;
  fps: number;
  getTrackHeight: (group: string) => number;
  dispatch: (cmd: any) => void;
  setClipContextMenu: (menu: any) => void;
  /** Starts the gesture in `useTimelineDragSession` (batch + listeners). */
  beginClipDrag: (e: { clientX: number; clientY: number }, clipId: string) => void;
  clipByIdRef: React.MutableRefObject<Map<string, Clip>>;
  /**
   * Audio Workspace override: when set, clip-body mousedowns drive the audio
   * editing tools instead of the engine's tool set:
   *   select/envelope → time-range selection gesture (never moves the clip)
   *   split           → split the clip at the cursor position
   *   move            → behave as the engine "select" tool (drag to move)
   */
  audioToolOverride?: "select" | "split" | "move" | "envelope" | null;
  beginRangeDrag?: (e: React.MouseEvent, clipId: string) => void;
}

export function useTimelineClipInteractions({
  activeTool,
  pixelsPerMs,
  fps,
  getTrackHeight,
  dispatch,
  setClipContextMenu,
  beginClipDrag,
  clipByIdRef,
  audioToolOverride = null,
  beginRangeDrag,
}: ClipInteractionsParams) {
  const [razorHover, setRazorHover] = useState<{
    clipId: string;
    trackId: string;
    frame: number;
    frameMs: number;
    x: number;
    top: number;
    height: number;
    visible: boolean;
  } | null>(null);

  const razorHoverRef = useRef(razorHover);
  razorHoverRef.current = razorHover;
  const razorFlushRef = useRef<() => void>(() => {});
  const razorEventRef = useRef<{ clientX: number; clipId: string; rectLeft: number } | null>(null);
  const razorRafRef = useRef<number | null>(null);
  const selectionRequestRef = useRef(0);

  useEffect(() => {
    const unsubscribe = engineStore.subscribe((_state, command) => {
      if (command?.type === "SET_SELECTION" || command?.type === "LOAD_PROJECT" || command === null) {
        selectionRequestRef.current++;
      }
    }, { skipPlayhead: true });
    return () => {
      selectionRequestRef.current++;
      unsubscribe();
    };
  }, [activeTool, audioToolOverride]);

  const getPlayheadTime = useCallback(() => engineStore.getState().ui?.playheadTime ?? 0, []);

  const handleClipClick = useCallback(
    (e: React.MouseEvent, clipId: string) => {
      const selectionRequest = ++selectionRequestRef.current;
      // Audio Workspace tools own the body click behavior entirely
      // (the range gesture handles selection/seek on release).
      if (audioToolOverride === "select" || audioToolOverride === "envelope" || audioToolOverride === "split") {
        e.stopPropagation();
        e.preventDefault();
        return;
      }
      const effectiveTool = audioToolOverride === "move" ? "select" : activeTool;
      e.stopPropagation();
      const liveState = engineStore.getState();
      const isAlreadySelected = (liveState.ui?.selection ?? []).includes(clipId);

      if (e.button === 2 || (e as any).type === "contextmenu") {
        e.preventDefault();
        if (!isAlreadySelected) {
          const linked = engineStore.getState();
          const ids = (linked.clips[clipId]
            ? getLinkedClipIds(linked, clipId)
            : [clipId]) as string[];
          dispatch(setSelection(ids));
        }
        const clip = engineStore.getState().clips[clipId];
        const track = clip ? engineStore.getState().tracks[clip.trackId] : undefined;
        if (clip && track) {
          const menuHeight = 420;
          const menuY = e.clientY - menuHeight + 10;
          setClipContextMenu({
            x: e.clientX,
            y: Math.max(50, menuY),
            clipId: clip.id,
            clipName: clip.name || clip.type,
            clipType: clip.type,
            isEnabled: clip.details?.enabled !== false,
            isLocked: track.locked || false,
            isLinked: !!clip.linkGroupId,
          });
        }
        return;
      }

      e.preventDefault();

      if (effectiveTool === "select") {
        const getLinkedGroup = (id: string): string[] => getLinkedClipIds(engineStore.getState(), id);
        if (e.shiftKey || e.ctrlKey || e.metaKey) {
          const currentSelection = engineStore.getState().ui?.selection ?? [];
          // D23: add and toggle-off both operate on the linked group - the
          // old toggle-off left the companion selected.
          dispatch(setSelection(toggleLinkedSelection(currentSelection, clipId, getLinkedGroup(clipId))));
        } else {
          dispatch(setSelection(getLinkedGroup(clipId)));
        }
      } else if (effectiveTool === "trackSelect") {
        const state = engineStore.getState();
        const clip = state.clips[clipId];
        if (!clip) return;
        const generation = getProjectSwitchGeneration();
        const allTracks = e.shiftKey;
        void (async () => {
          const ids = await trackForwardSelection(state, {
            anchorClipId: clipId,
            originTimeMs: 0,
            allTracks,
          });
          const current = engineStore.getState();
          if (selectionRequest !== selectionRequestRef.current || isProjectSwitchInProgress() ||
              generation !== getProjectSwitchGeneration() || current.clips !== state.clips ||
              current.tracks !== state.tracks) return;
          if (ids.length > 0) dispatch(setSelection(ids));
        })();
      } else if (effectiveTool === "razor") {
        const clip = engineStore.getState().clips[clipId];
        if (!clip) return;
        const hover = razorHoverRef.current;
        const cutMs = hover && hover.clipId === clipId ? hover.frameMs : getPlayheadTime();
        if (cutMs > clip.display.from && cutMs < clip.display.to) {
          requestTimelineSplit(engineStore.getState(), clipId, cutMs, dispatch);
        }
      } else if (effectiveTool === "rippleEdit") {
        dispatch(setSelection(getLinkedClipIds(engineStore.getState(), clipId)));
      } else if (effectiveTool !== "pen" && effectiveTool !== "rectangle") {
        // TXT-008: modifier clicks multi-select (linked-group toggle,
        // same as the Select branch); plain clicks keep the existing
        // single-clip behaviour. The placement tool stays active.
        dispatch(
          setSelection(
            selectionAfterClipClick(
              engineStore.getState().ui?.selection ?? [],
              clipId,
              getLinkedClipIds(engineStore.getState(), clipId),
              e,
            ),
          ),
        );
      }
    },
    [dispatch, activeTool, getPlayheadTime, setClipContextMenu, audioToolOverride],
  );

  const handleEmptyContextMenu = useCallback(
    (e: React.MouseEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest(".clip")) return;
      if (target.closest("[data-no-panel-toggle]")) return;
      e.preventDefault();
      e.stopPropagation();
      const state = engineStore.getState();
      const sel = (state.ui?.selection ?? []) as string[];
      const firstId = sel.length > 0 ? sel[0] : Object.keys(state.clips)[0];
      const firstClip = firstId ? (state.clips[firstId] as Clip | undefined) : undefined;
      const track = firstClip ? (state.tracks[firstClip.trackId] as any) : null;
      if (firstClip && track) {
        setClipContextMenu({
          x: e.clientX,
          y: e.clientY,
          clipId: firstClip.id,
          clipName: firstClip.name || firstClip.type,
          clipType: firstClip.type,
          isEnabled: (firstClip.details?.enabled as boolean | undefined) !== false,
          isLocked: !!track.locked,
          isLinked: !!firstClip.linkGroupId,
        });
      } else {
        setClipContextMenu({
          x: e.clientX,
          y: e.clientY,
          clipId: firstClip?.id ?? "__empty__",
          clipName: firstClip?.name ?? "Timeline",
          clipType: firstClip?.type ?? "video",
          isEnabled: true,
          isLocked: false,
          isLinked: false,
        });
      }
    },
    [setClipContextMenu],
  );

  const handleClipMouseDown = useCallback(
    (e: React.MouseEvent, clipId: string) => {
      if (audioToolOverride === "split") {
        const clip = engineStore.getState().clips[clipId];
        if (!clip) return;
        e.stopPropagation();
        e.preventDefault();
        const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
        const localX = e.clientX - rect.left;
        const splitMs = clip.display.from + localX / pixelsPerMs;
        if (splitMs > clip.display.from && splitMs < clip.display.to) {
          requestTimelineSplit(engineStore.getState(), clipId, splitMs, dispatch);
        }
        return;
      }
      if (audioToolOverride === "select" || audioToolOverride === "envelope") {
        beginRangeDrag?.(e, clipId);
        return;
      }
      if (activeTool === "select" || activeTool === "rippleEdit") {
        e.stopPropagation();
        const clip = engineStore.getState().clips[clipId];
        if (!clip) return;
        // Window-level listeners live in the drag session, so the gesture
        // survives the pointer leaving the timeline.
        beginClipDrag(e, clipId);
      }
    },
    [activeTool, beginClipDrag, audioToolOverride, beginRangeDrag, dispatch, pixelsPerMs],
  );

  const runRazorFlush = useCallback(() => {
    razorRafRef.current = null;
    const evt = razorEventRef.current;
    razorEventRef.current = null;
    if (!evt) return;
    const { clientX, clipId, rectLeft } = evt;
    const clip = engineStore.getState().clips[clipId];
    if (!clip) {
      if (razorHoverRef.current) setRazorHover(null);
      return;
    }
    const localX = clientX - rectLeft;
    const cursorMs = clip.display.from + localX / pixelsPerMs;
    const frame = Math.round((cursorMs / 1000) * fps);
    const frameMs = (frame / fps) * 1000;
    if (frameMs < clip.display.from || frameMs >= clip.display.to) {
      if (razorHoverRef.current) setRazorHover(null);
      return;
    }
    const track = engineStore.getState().tracks[clip.trackId];
    if (!track) {
      if (razorHoverRef.current) setRazorHover(null);
      return;
    }
    const trackGroup = getTrackGroup(track);
    const trackHeight = getTrackHeight(trackGroup);
    const trackEl = document.querySelector(`[data-track-id="${clip.trackId}"]`) as HTMLElement | null;
    const contentEl = trackEl?.parentElement?.parentElement?.parentElement;
    let top = 0;
    let height = trackHeight;
    if (trackEl) {
      const tRect = trackEl.getBoundingClientRect();
      if (contentEl) {
        const cRect = contentEl.getBoundingClientRect();
        top = tRect.top - cRect.top;
      } else {
        top = tRect.top;
      }
      height = tRect.height;
    }
    const x = frameMs * pixelsPerMs;
    const prev = razorHoverRef.current;
    if (
      prev &&
      prev.clipId === clipId &&
      prev.frame === frame &&
      prev.x === x &&
      prev.top === top &&
      prev.height === height
    ) {
      return;
    }
    setRazorHover({
      clipId,
      trackId: clip.trackId,
      frame,
      frameMs,
      x,
      top,
      height,
      visible: true,
    });
  }, [pixelsPerMs, fps, getTrackHeight]);

  razorFlushRef.current = runRazorFlush;

  const handleClipMouseMove = useCallback(
    (e: React.MouseEvent, clipId: string) => {
      if (activeTool !== "razor" && activeTool !== "rippleEdit") {
        if (razorHoverRef.current) setRazorHover(null);
        return;
      }
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      razorEventRef.current = { clientX: e.clientX, clipId, rectLeft: rect.left };
      if (razorRafRef.current === null) {
        razorRafRef.current = requestAnimationFrame(() => razorFlushRef.current?.());
      }
    },
    [activeTool],
  );

  const handleClipMouseLeave = useCallback(() => {
    if (razorRafRef.current !== null) {
      cancelAnimationFrame(razorRafRef.current);
      razorRafRef.current = null;
    }
    razorEventRef.current = null;
    if (razorHoverRef.current) setRazorHover(null);
  }, []);

  const handleClipClickFor = useCallback(
    (e: React.MouseEvent, clipId: string) => handleClipClick(e, clipId),
    [handleClipClick],
  );
  const handleClipMouseDownFor = useCallback(
    (e: React.MouseEvent, clipId: string) => handleClipMouseDown(e, clipId),
    [handleClipMouseDown],
  );
  const handleClipMouseMoveFor = useCallback(
    (e: React.MouseEvent, clipId: string) => handleClipMouseMove(e, clipId),
    [handleClipMouseMove],
  );
  const handleTrimStartFor = useCallback(
    (clipId: string, edge: "left" | "right", e: React.MouseEvent) => {
      const clip = clipByIdRef.current.get(clipId);
      if (!clip) return;
      startClipTrimDrag({ clip, edge, e, pixelsPerMs, dispatch });
    },
    [clipByIdRef, pixelsPerMs, dispatch],
  );

  return {
    razorHover,
    handleClipClick,
    handleEmptyContextMenu,
    handleClipMouseDown,
    handleClipMouseMove,
    handleClipMouseLeave,
    handleClipClickFor,
    handleClipMouseDownFor,
    handleClipMouseMoveFor,
    handleClipMouseLeaveStable: handleClipMouseLeave,
    handleTrimStartFor,
  };
}
