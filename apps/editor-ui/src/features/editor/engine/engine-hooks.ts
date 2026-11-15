/**
 * engine-hooks.ts
 * React hooks for editor-engine integration.
 * Uses useSyncExternalStore with stable selectors.
 */

import { useSyncExternalStore, useMemo, useEffect, useState, useCallback, useRef } from "react";
import { engineStore } from "./engine-core";
import type { Project } from "./engine-core";
import { groupFontFamilies } from "../utils/fonts";
import { isNativeShell } from "../bridge/native-event-bridge";
import {
  getNativeHistorySnapshot,
  subscribeNativeHistoryState,
} from "../bridge/native-history-state";

function subscribe(callback: () => void): () => void {
  return engineStore.subscribe(() => callback());
}

function getSnapshot(): Project {
  return engineStore.getState();
}

function getServerSnapshot(): Project {
  return engineStore.getState();
}

/**
 * Get the current engine state.
 */
export function useEngineState(): Project {
  return useSyncExternalStore(
    subscribe,
    getSnapshot,
    getServerSnapshot
  );
}

/**
 * Select a specific slice of engine state.
 * The selector should be stable - wrap in useCallback outside or use the typed selectors below.
 */
export function useEngineSelector<T>(selector: (state: Project) => T): T {
  const state = useEngineState();
  return useMemo(() => selector(state), [state, selector]);
}

// Shallow array comparison helper
function shallowArrayEqual(a: unknown[], b: unknown[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

/**
 * Get current selection from engine.
 */
export function useEngineSelection(): string[] {
  const state = useEngineState();
  return useMemo(() => state.ui.selection ?? [], [state.ui.selection]);
}

/**
 * Get the current playhead time from engine.
 *
 * REMOVED (Phase 0): a second `useEnginePlayhead` used to live here, built on
 * `useEngineState()` — a subscription to the ENTIRE project. During playback
 * that re-runs on every store notification even for consumers that only need
 * the playhead, and the barrel (`engine/index.ts`) re-exports the
 * `useEngineSelector`-based hook from `engine-provider.tsx` instead, so this
 * one was reachable only by deep import — a silent performance trap. The single
 * playhead hook now lives in `engine-provider.tsx` (`useEnginePlayhead`), which
 * is what every consumer should import.
 */

/**
 * Get current zoom from engine.
 */
export function useEngineZoom(): number {
  const state = useEngineState();
  return useMemo(() => state.ui.zoom ?? (1 / 300), [state.ui.zoom]);
}

/**
 * Get all tracks from engine.
 */
export function useEngineTracks() {
  const state = useEngineState();
  return useMemo(() => Object.values(state.tracks), [state.tracks]);
}

/**
 * Get all clips from engine.
 */
export function useEngineClips() {
  const state = useEngineState();
  return useMemo(() => Object.values(state.clips), [state.clips]);
}

/**
 * Get undo/redo state.
 * Subscribes to engine-store changes so canUndo/canRedo update as the
 * history stack grows/shrinks. The previous version here accidentally
 * tied canUndo to the selection length, which made the buttons wrong.
 */
export function useEngineHistory() {
  const [history, setHistory] = useState(() => ({
    canUndo: engineStore.canUndo,
    canRedo: engineStore.canRedo,
  }));
  useEffect(() => {
    const update = () =>
      setHistory({ canUndo: engineStore.canUndo, canRedo: engineStore.canRedo });
    update();
    return engineStore.subscribe(update, { skipPlayhead: true });
  }, []);
  return history;
}

/**
 * Convenience hook for selection.
 */
export function useEngineSelectedClips() {
  const selection = useEngineSelection();
  const clips = useEngineClips();
  return useMemo(() => 
    selection.map((id) => clips.find((c) => c.id === id)).filter(Boolean),
    [selection, clips]
  );
}

// ─── Layout State Hooks ─────────────────────────────────────────────────────

export function useLayoutState() {
  const state = useEngineState();
  return useMemo(() => ({
    activeMenuItem: state.ui.activeMenuItem ?? null,
    showMenuItem: state.ui.showMenuItem ?? false,
    showControlItem: state.ui.showControlItem ?? false,
    showToolboxItem: state.ui.showToolboxItem ?? false,
    activeToolboxItem: state.ui.activeToolboxItem ?? null,
    floatingControl: state.ui.floatingControl ?? null,
    drawerOpen: state.ui.drawerOpen ?? false,
    controItemDrawerOpen: state.ui.controItemDrawerOpen ?? false,
    typeControlItem: state.ui.typeControlItem ?? "",
    labelControlItem: state.ui.labelControlItem ?? "",
    cropTarget: state.ui.cropTarget ?? null,
    showVideoScopes: state.ui.showVideoScopes ?? false,
    workspace: state.ui.workspace ?? "edit",
  }), [
    state.ui.activeMenuItem,
    state.ui.showMenuItem,
    state.ui.showControlItem,
    state.ui.showToolboxItem,
    state.ui.activeToolboxItem,
    state.ui.floatingControl,
    state.ui.drawerOpen,
    state.ui.controItemDrawerOpen,
    state.ui.typeControlItem,
    state.ui.labelControlItem,
    state.ui.cropTarget,
    state.ui.showVideoScopes,
    state.ui.workspace,
  ]);
}

// ─── Crop State Hooks ───────────────────────────────────────────────────────

export function useCropState() {
  const state = useEngineState();
  return useMemo(() => ({
    cropTarget: state.ui.cropTarget ?? null,
    cropArea: state.ui.cropArea ?? [0, 0, 0, 0],
    cropSrc: state.ui.cropSrc ?? "",
    cropElement: state.ui.cropElement ?? null,
    cropFileLoading: state.ui.cropFileLoading ?? false,
    cropStep: state.ui.cropStep ?? 0,
    cropScale: state.ui.cropScale ?? 1,
    cropSize: state.ui.cropSize ?? { width: 0, height: 0 },
  }), [
    state.ui.cropTarget,
    state.ui.cropArea,
    state.ui.cropSrc,
    state.ui.cropElement,
    state.ui.cropFileLoading,
    state.ui.cropStep,
    state.ui.cropScale,
    state.ui.cropSize,
  ]);
}

// ─── Download State Hooks ───────────────────────────────────────────────────

export function useDownloadState() {
  const state = useEngineState();
  return useMemo(() => ({
    projectId: state.ui.projectId ?? "",
    exporting: state.ui.exporting ?? false,
    exportType: state.ui.exportType ?? "mp4",
    exportProgress: state.ui.exportProgress ?? 0,
    exportOutput: state.ui.exportOutput ?? null,
    displayProgressModal: state.ui.displayProgressModal ?? false,
    exportStage: state.ui.exportStage ?? "",
    exportDetail: state.ui.exportDetail ?? "",
    exportElapsedMs: state.ui.exportElapsedMs ?? 0,
    exportEstimatedMs: state.ui.exportEstimatedMs ?? 0,
    exportTotalFrames: state.ui.exportTotalFrames ?? 0,
    exportCurrentFrame: state.ui.exportCurrentFrame ?? 0,
  }), [
    state.ui.projectId,
    state.ui.exporting,
    state.ui.exportType,
    state.ui.exportProgress,
    state.ui.exportOutput,
    state.ui.displayProgressModal,
    state.ui.exportStage,
    state.ui.exportDetail,
    state.ui.exportElapsedMs,
    state.ui.exportEstimatedMs,
    state.ui.exportTotalFrames,
    state.ui.exportCurrentFrame,
  ]);
}

// ─── Folder State Hooks ─────────────────────────────────────────────────────

export function useFolderState() {
  const state = useEngineState();
  return useMemo(() => ({
    valueFolder: state.ui.valueFolder ?? "",
    folderVideos: state.ui.folderVideos ?? [],
  }), [state.ui.valueFolder, state.ui.folderVideos]);
}

// ─── Upload State Hooks ─────────────────────────────────────────────────────

export function useUploads() {
  const state = useEngineState();
  return useMemo(() => state.uploads ?? [], [state.uploads]);
}

export function useFolders() {
  const state = useEngineState();
  return useMemo(() => state.folders ?? [], [state.folders]);
}

export function useMediaAssets() {
  const state = useEngineState();
  return useMemo(() => state.mediaAssets ?? [], [state.mediaAssets]);
}

export function useShowUploadModal() {
  const state = useEngineState();
  return useMemo(() => state.showUploadModal ?? false, [state.showUploadModal]);
}

// ─── Font State Hooks ───────────────────────────────────────────────────────

export function useFonts() {
  const state = useEngineState();
  return useMemo(() => state.fonts ?? [], [state.fonts]);
}

export function useCompactFonts() {
  const state = useEngineState();
  return useMemo(() => groupFontFamilies(state.fonts ?? []), [state.fonts]);
}

// ─── Keyframe State Hooks ─────────────────────────────────────────────────

export function useKeyframesByClip() {
  const state = useEngineState();
  return useMemo(() => state.keyframesByClip ?? {}, [state.keyframesByClip]);
}

export function useClipKeyframes(clipId: string) {
  const state = useEngineState();
  return useMemo(() => state.keyframesByClip?.[clipId] ?? {}, [state.keyframesByClip, clipId]);
}

// ─── Runtime Refs ─────────────────────────────────────────────────────────
// Phase 4: usePlayerRef is gone with the Remotion player — every reader now
// takes the playhead from the engine store (the native clock's mirror).

export function useSceneMoveableRef() {
  const state = useEngineState();
  return useMemo(() => state.sceneMoveableRef ?? null, [state.sceneMoveableRef]);
}

export function useBackground() {
  const state = useEngineState();
  return useMemo(() => state.background ?? { type: "color", value: "transparent" }, [state.background]);
}

export function useViewTimeline() {
  const state = useEngineState();
  return useMemo(() => state.viewTimeline ?? true, [state.viewTimeline]);
}

// ─── Marker Hooks ───────────────────────────────────────────────────────────

export function useTimelineMarkers() {
  const state = useEngineState();
  return useMemo(() => state.timelineMarkers ?? [], [state.timelineMarkers]);
}

export function useMarkerById(id: string) {
  const state = useEngineState();
  return useMemo(() => state.timelineMarkers?.find((m) => m.id === id), [state.timelineMarkers, id]);
}

export function useMarkersInRange(fromMs: number, toMs: number) {
  const state = useEngineState();
  return useMemo(() => (state.timelineMarkers ?? []).filter(
    (m) => m.timeMs >= fromMs && m.timeMs <= toMs
  ), [state.timelineMarkers, fromMs, toMs]);
}

export function useMarkerTimes() {
  const state = useEngineState();
  return useMemo(() => (state.timelineMarkers ?? []).map((m) => m.timeMs), [state.timelineMarkers]);
}

// ─── Undo/Redo Hooks ───────────────────────────────────────────────────────

// In the native shell Rust owns history (120 entries vs the web's 10), so
// availability comes from the cached native snapshot — refreshed by the
// Lock 3 revision mirror on every content mutation and explicitly after
// each native-authority gesture. Outside the shell the TS store is the
// authority, exactly as before.
export function useCanUndo(): boolean {
  const [can, setCan] = useState(() =>
    isNativeShell() ? getNativeHistorySnapshot().canUndo : engineStore.canUndo,
  );
  useEffect(() => {
    if (!isNativeShell()) {
      const unsub = engineStore.subscribe(() => setCan(engineStore.canUndo), { skipPlayhead: true });
      setCan(engineStore.canUndo);
      return unsub;
    }
    const update = () => setCan(getNativeHistorySnapshot().canUndo);
    update();
    const unsubNative = subscribeNativeHistoryState(update);
    // Local hydrates (LOAD_PROJECT with skipHistory) still notify engine
    // listeners — staying subscribed paints the hydrate early when it lands
    // ahead of the mirror event.
    const unsubLocal = engineStore.subscribe(update, { skipPlayhead: true });
    return () => {
      unsubNative();
      unsubLocal();
    };
  }, []);
  return can;
}

export function useRecentHistory(
  limit = 5,
): { commandType: string; description?: string; detail?: string }[] {
  const [entries, setEntries] = useState(() => engineStore.getRecentHistory(limit));
  useEffect(() => {
    const unsub = engineStore.subscribe(() => setEntries(engineStore.getRecentHistory(limit)), { skipPlayhead: true });
    setEntries(engineStore.getRecentHistory(limit));
    return unsub;
  }, [limit]);
  return entries;
}

export function useCanRedo(): boolean {
  const [can, setCan] = useState(() =>
    isNativeShell() ? getNativeHistorySnapshot().canRedo : engineStore.canRedo,
  );
  useEffect(() => {
    if (!isNativeShell()) {
      const unsub = engineStore.subscribe(() => setCan(engineStore.canRedo), { skipPlayhead: true });
      setCan(engineStore.canRedo);
      return unsub;
    }
    const update = () => setCan(getNativeHistorySnapshot().canRedo);
    update();
    const unsubNative = subscribeNativeHistoryState(update);
    const unsubLocal = engineStore.subscribe(update, { skipPlayhead: true });
    return () => {
      unsubNative();
      unsubLocal();
    };
  }, []);
  return can;
}
