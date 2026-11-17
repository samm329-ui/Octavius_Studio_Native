/**
 * audio-editor-store.ts — workspace-scoped UI state for the Audio Workspace.
 *
 * Deliberately SEPARATE from the project/engine state: panel arrangement,
 * tool selection, view mode, favorites and the range selection are editing
 * UI state, not project content (see the milestone spec, §4 rules).
 * Nothing here is persisted into the project or its keyframes.
 *
 * Implementation: a tiny external store + useSyncExternalStore, mirroring the
 * engine-wide pattern (audioAnalysisEngine) so subscribing panels re-render
 * without dragging the whole workspace along on every drag tick.
 */

import { useSyncExternalStore } from "react";

export type AudioToolId = "select" | "split" | "move" | "envelope";
export type AudioViewMode = "waveform" | "spectrogram" | "combined";
/** Console bar content tabs (reference console toolbar). */
export type AudioConsoleTab = "console" | "insert" | "automation" | "analysis" | "meters";
/** Analysis panel tabs — one large instrument, or a two-up split. */
export type AudioAnalysisTab = "split" | "waveform" | "spectrogram" | "spectrum" | "analyzer3d" | "loudness" | "output";
export type AudioApplyScope = "clip" | "range" | "track";
export type AudioBrowserTab = "media" | "effects" | "presets" | "tools" | "favorites";

export interface AudioRangeSelection {
  clipId: string;
  /** Clip-local window, milliseconds. 0 = visible clip start. */
  startMs: number;
  endMs: number;
}

export interface SpectralSelection {
  lowHz: number;
  highHz: number;
}

export interface AudioEditorState {
  tool: AudioToolId;
  viewMode: AudioViewMode;
  snapEnabled: boolean;
  loopSelection: boolean;
  rangeSelection: AudioRangeSelection | null;
  /** Time-frequency band from a spectrogram drag (log-scaled Hz). */
  spectralSelection: SpectralSelection | null;
  /** Effect id of the rack card focused in the inspector. */
  selectedRackEffectId: string | null;
  /** "range:<id>" selects a range-effect attachment; plain ids select clip or
   *  track-chain effects (disambiguated by the inspector against both lists). */
  consoleTab: AudioConsoleTab;
  /** Bottom-right analysis panel: one focused module, or a two-up split. */
  analysisTab: AudioAnalysisTab;
  /** Which browser tab is showing — owned here so rack/empty states can
   *  route the user to the Effects library with one action. */
  browserTab: AudioBrowserTab;
  /** Where Add-buttons insert: selected clip, its active range, or its track. */
  applyScope: AudioApplyScope;
  /** Track whose production console the workspace shows (UI-only, not project state). */
  selectedTrackId: string | null;
  /** Pinned audio effect kinds for the browser's Favorites tab. */
  favorites: string[];
}

const DEFAULT_STATE: AudioEditorState = {
  tool: "select",
  viewMode: "waveform",
  snapEnabled: true,
  loopSelection: false,
  rangeSelection: null,
  spectralSelection: null,
  selectedRackEffectId: null,
  consoleTab: "console",
  analysisTab: "spectrum",
  browserTab: "media",
  favorites: [],
  applyScope: "clip",
  selectedTrackId: null,
};

const FAVORITES_KEY = "octavius.audioWorkspace.favorites";

function loadFavorites(): string[] {
  try {
    if (typeof localStorage === "undefined") return [];
    const raw = localStorage.getItem(FAVORITES_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed)
      ? parsed.filter((k): k is string => typeof k === "string")
      : [];
  } catch {
    return [];
  }
}

function saveFavorites(favorites: string[]): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(FAVORITES_KEY, JSON.stringify(favorites));
    }
  } catch {
    // Local persistence is best-effort; never break editing over it.
  }
}

class AudioEditorStore {
  private state: AudioEditorState = {
    ...DEFAULT_STATE,
    favorites: loadFavorites(),
  };
  private listeners = new Set<() => void>();

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getState = (): AudioEditorState => this.state;

  private set(patch: Partial<AudioEditorState>): void {
    const next = { ...this.state, ...patch };
    this.state = next;
    for (const l of this.listeners) l();
  }

  setTool = (tool: AudioToolId) => this.set({ tool });
  setViewMode = (viewMode: AudioViewMode) => this.set({ viewMode });
  setSnapEnabled = (snapEnabled: boolean) => this.set({ snapEnabled });
  setLoopSelection = (loopSelection: boolean) => this.set({ loopSelection });
  setConsoleTab = (consoleTab: AudioConsoleTab) => this.set({ consoleTab });
  setAnalysisTab = (analysisTab: AudioAnalysisTab) => this.set({ analysisTab });
  setBrowserTab = (browserTab: AudioBrowserTab) => this.set({ browserTab });
  setSelectedRackEffectId = (selectedRackEffectId: string | null) =>
    this.set({ selectedRackEffectId });
  setApplyScope = (applyScope: AudioApplyScope) => this.set({ applyScope });
  setSelectedTrackId = (selectedTrackId: string | null) => this.set({ selectedTrackId });

  setRangeSelection = (rangeSelection: AudioRangeSelection | null) =>
    this.set({ rangeSelection });

  /** Patch the current range selection (drag in flight). */
  updateRangeSelection = (
    clipId: string,
    startMs: number,
    endMs: number,
  ): void => {
    const s = Math.max(0, Math.min(startMs, endMs));
    const e = Math.max(0, Math.max(startMs, endMs));
    this.set({ rangeSelection: { clipId, startMs: s, endMs: e } });
  };

  setSpectralSelection = (spectralSelection: SpectralSelection | null) =>
    this.set({ spectralSelection });

  clearSelection = () =>
    this.set({ rangeSelection: null, spectralSelection: null });

  toggleFavorite = (kind: string) => {
    const favorites = this.state.favorites.includes(kind)
      ? this.state.favorites.filter((k) => k !== kind)
      : [...this.state.favorites, kind];
    saveFavorites(favorites);
    this.set({ favorites });
  };

  reset = () =>
    this.set({
      ...DEFAULT_STATE,
      favorites: this.state.favorites,
      applyScope: this.state.applyScope,
      browserTab: this.state.browserTab,
    });
}

export const audioEditorStore = new AudioEditorStore();

export function useAudioEditor(): {
  state: AudioEditorState;
  store: AudioEditorStore;
} {
  const state = useSyncExternalStore(
    audioEditorStore.subscribe,
    audioEditorStore.getState,
    audioEditorStore.getState,
  );
  return { state, store: audioEditorStore };
}

/** Selective subscription: re-renders only when the tool changes. */
export function useAudioEditorTool(): AudioToolId {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().tool,
    () => audioEditorStore.getState().tool,
  );
}

/** Selective subscription: re-renders only when the view mode changes. */
export function useAudioEditorViewMode(): AudioViewMode {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().viewMode,
    () => audioEditorStore.getState().viewMode,
  );
}

/** Selective subscription: the unified snap flag (range-select gesture +
 *  clip/track dragging). The Audio Workspace has ONE snap authority. */
export function useAudioEditorSnapEnabled(): boolean {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().snapEnabled,
    () => audioEditorStore.getState().snapEnabled,
  );
}

/** Selective subscription: the track whose console the workspace shows. */
export function useAudioEditorSelectedTrackId(): string | null {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().selectedTrackId,
    () => audioEditorStore.getState().selectedTrackId,
  );
}

/** Selective subscription: the apply-scope segmented control's value. */
export function useAudioEditorApplyScope(): AudioApplyScope {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().applyScope,
    () => audioEditorStore.getState().applyScope,
  );
}

/** Selective subscription: the active browser tab. */
export function useAudioBrowserTab(): AudioBrowserTab {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().browserTab,
    () => audioEditorStore.getState().browserTab,
  );
}

/** Selective subscription: the console bar's active tab. */
export function useAudioConsoleTab(): AudioConsoleTab {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().consoleTab,
    () => audioEditorStore.getState().consoleTab,
  );
}

/** Selective subscription: the analysis panel's active tab. */
export function useAudioAnalysisTab(): AudioAnalysisTab {
  return useSyncExternalStore(
    audioEditorStore.subscribe,
    () => audioEditorStore.getState().analysisTab,
    () => audioEditorStore.getState().analysisTab,
  );
}
