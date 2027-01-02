import type {
  Project, Track, Clip, Sequence, Transition, Transform, AppliedEffect, Mask, ClipMasks,
  TimelineMarker, UIState, UploadedFile, MediaAsset, FontData, GlobalGradingState,
  SubscribeOptions
} from "./types";

import type { EditorCommand } from "./commands";
import { applyPresentation, isPresentationCommand } from "./presentation";
import { createEmptyProject, clampPlayheadToContent } from "./factories";
import { dbg, dbgOnce } from "../../utils/debug-logger";
import { setStoreListeners } from "../../player/playback-resource-counters";
import { markSpan, perfProbeEnabled, publishPerfSection } from "../../render/perf-probe";
import { isBlockedDuringPreview, isPreviewModeActive } from "../../preview-mode";

// ─── History ──────────────────────────────────────────────────────────────────

const _storePerf = {
  listeners: 0,
  playheadCount: 0,
  playheadMs: 0,
  playheadMax: 0,
  otherCount: 0,
  otherMax: 0,
  playheadWake: 0,
  windowStart: performance.now(),
};
// Phase 0 attribution: per-LISTENER cost, so a 150ms block names the subscriber
// that produced it instead of only being counted in the dispatch total. Gated
// by the probe (off by default); keyed by listener NAME so two components using
// the same selector aggregate into one honest row.
interface ListenerCostRow {
  calls: number;
  totalMs: number;
  maxMs: number;
}
const _listenerCost = new Map<string, ListenerCostRow>();
function _recordListenerCost(name: string, ms: number): void {
  let row = _listenerCost.get(name);
  if (!row) {
    row = { calls: 0, totalMs: 0, maxMs: 0 };
    _listenerCost.set(name, row);
  }
  row.calls += 1;
  row.totalMs += ms;
  if (ms > row.maxMs) row.maxMs = ms;
}
const _TOP_LISTENERS = 8;
function _publishListenerCost(): void {
  if (_listenerCost.size === 0) return;
  const rows = [..._listenerCost.entries()]
    .map(([name, row]) => ({
      name,
      calls: row.calls,
      totalMs: Math.round(row.totalMs * 100) / 100,
      maxMs: Math.round(row.maxMs * 100) / 100,
    }))
    .sort((a, b) => b.totalMs - a.totalMs)
    .slice(0, _TOP_LISTENERS);
  _listenerCost.clear();
  publishPerfSection("store-listeners", {
    trackedNames: rows.length,
    top: rows,
  });
}

/**
 * The 1-second window is flushed BY a dispatch, which means the final window
 * of a burst is never published: playback stops, no further dispatch arrives,
 * and the most interesting window — the one where the stutter happened — stays
 * unpublished forever.
 *
 * While the probe is armed, a matching interval flushes the window so the last
 * one is never lost. It is installed lazily on the first armed dispatch and
 * tears ITSELF down on the first tick after the probe is disarmed, so nothing
 * survives disarm and nothing exists at all in normal play.
 */
let _perfFlushTimer: ReturnType<typeof setInterval> | null = null;
function _syncPerfFlushTimer(): void {
  if (_perfFlushTimer !== null) return;
  if (typeof setInterval !== "function") return;
  _perfFlushTimer = setInterval(() => {
    if (!perfProbeEnabled()) {
      if (_perfFlushTimer !== null) {
        clearInterval(_perfFlushTimer);
        _perfFlushTimer = null;
      }
      return;
    }
    _tickStorePerf();
  }, 1000);
}

function _tickStorePerf(): void {
  const now = performance.now();
  if (now - _storePerf.windowStart < 1000) return;
  _storePerf.windowStart = now;
  // Loop-degradation accounting (Issue 2): publish live store-listener count.
  try {
    setStoreListeners(_storePerf.listeners);
  } catch {
    /* ignore */
  }
  if (_storePerf.playheadCount > 0) {
    dbg("store", "STORE WINDOW SUMMARY", {
      playheadDispatches: _storePerf.playheadCount,
      playheadAvgMs: (_storePerf.playheadMs / _storePerf.playheadCount).toFixed(2),
      playheadMaxMs: +_storePerf.playheadMax.toFixed(2),
      otherDispatches: _storePerf.otherCount,
      otherMaxMs: +_storePerf.otherMax.toFixed(2),
      activeListeners: _storePerf.listeners,
      playheadWake: _storePerf.playheadWake,
    });
  }
  _storePerf.playheadCount = 0;
  _storePerf.playheadMs = 0;
  _storePerf.playheadMax = 0;
  _storePerf.otherCount = 0;
  _storePerf.otherMax = 0;
  _storePerf.playheadWake = 0;
  // Phase 0: flush the per-listener attribution on the same 1s boundary as the
  // dispatch totals, so one snapshot has both "how long" and "who".
  if (perfProbeEnabled()) _publishListenerCost();
}
function _bumpStorePerf(type: string, ms: number): void {
  if (type === "SET_PLAYHEAD") {
    _storePerf.playheadCount++;
    _storePerf.playheadMs += ms;
    if (ms > _storePerf.playheadMax) _storePerf.playheadMax = ms;
  } else {
    _storePerf.otherCount++;
    if (ms > _storePerf.otherMax) _storePerf.otherMax = ms;
  }
  // Window bridge for the FRAME SKIP console lines (debug-logger reads this)
  if (typeof window !== "undefined") {
    (window as any).__storePerf = {
      playheadAvg:
        _storePerf.playheadCount > 0
          ? _storePerf.playheadMs / _storePerf.playheadCount
          : 0,
      playheadMax: _storePerf.playheadMax,
      playheadCount: _storePerf.playheadCount,
      listeners: _storePerf.listeners,
      playheadWake: _storePerf.playheadWake,
    };
  }
  if (type === "SET_PLAYHEAD" && ms > 10) {
    // First heavy dispatch of the session — proves the peak per-call cost
    dbgOnce("store", `SET_PLAYHEAD dispatch took ${ms.toFixed(1)}ms`, { ms });
  }
  _tickStorePerf();
}

// Boot banner — proves on a fresh bundle that the store probe is loaded, so a
// hard-reload test can never silently run stale code again.
if (typeof window !== "undefined") {
  dbgOnce("store", "STORE TELEMETRY ACTIVE");
}

// ─── Store ────────────────────────────────────────────────────────────────────

// ── Editor commands that structurally mutate the timeline ───────────────────
// Used for (a) the edit-driven media warm-up and (b) the play-start reactivity
// gate that gives a freshly-mutated timeline a ~100ms stabilization window
// after a split/trim/move/delete before playback begins. SET_PLAYHEAD is NOT
// here: playhead changes are playback churn, not structure.
// EDIT_MUTATION_COMMANDS in types.ts

type StoreListener = (state: Project, command: EditorCommand | null) => void;

/** Per-subscription metadata. The name is what Phase 0 attribution reports. */
// SubscribeOptions in types.ts

interface ListenerEntry {
	name: string;
	/** Number of live subscriptions for this listener function (F11). */
	count: number;
}

export class EngineStore {
  private state: Project;
  private base: Project;
  private send: ((command: EditorCommand, opts?: { skipHistory?: boolean }) => unknown) | null = null;
  setCommandDispatcher(send: (command: EditorCommand, opts?: { skipHistory?: boolean }) => unknown): void {
    this.send = send;
  }
  private listeners = new Map<StoreListener, ListenerEntry>();
  private playheadSkip = new Set<StoreListener>();
  // The hot playhead path visits only subscribers that can observe it.
  // Keep Map iteration semantics, including subscriptions changed by a listener.
  private playheadListeners = new Map<StoreListener, ListenerEntry>();
  private batchDepth = 0;
  constructor(initialState?: Project) {
    this.state = initialState ?? createEmptyProject();
    this.base = this.state;
  }

  getState(): Project { return this.state; }

  subscribe(
    listener: StoreListener,
    opts?: SubscribeOptions,
  ): () => void {
    // Reference-counted by function identity: subscribing the same function
    // twice and unsubscribing once must leave the other subscription live
    // (F11).
    const existing = this.listeners.get(listener);
    this.listeners.set(listener, {
      name: opts?.name ?? existing?.name ?? "anonymous",
      count: (existing?.count ?? 0) + 1,
    });
    if (opts?.skipPlayhead) this.playheadSkip.add(listener);
    if (this.playheadSkip.has(listener)) {
      this.playheadListeners.delete(listener);
    } else {
      this.playheadListeners.set(listener, this.listeners.get(listener)!);
    }
    _storePerf.listeners = this.listeners.size;
    let subscribed = true;
    return () => {
      if (!subscribed) return;
      subscribed = false;
      const entry = this.listeners.get(listener);
      if (entry && entry.count > 1) {
        const updated = { ...entry, count: entry.count - 1 };
        this.listeners.set(listener, updated);
        if (!this.playheadSkip.has(listener)) this.playheadListeners.set(listener, updated);
        return;
      }
      this.listeners.delete(listener);
      this.playheadSkip.delete(listener);
      this.playheadListeners.delete(listener);
      _storePerf.listeners = this.listeners.size;
    };
  }

  /**
   * A bound property rather than a prototype method: callers hand `dispatch` to
   * helpers as a bare callback (the linked-clip drag pass does), and an unbound
   * method reference loses `this` there and throws inside `runDispatch` — the
   * second half of a linked drag then silently never moves.
   */
  dispatch = (command: EditorCommand, opts?: { skipHistory?: boolean }): void => {
    if (isBlockedDuringPreview(command.type)) return;
    if (isPresentationCommand(command)) this.applyPresentation(command);
    else if (this.send) void this.send(command, opts);
    else console.error("[EngineStore] native dispatcher unavailable", command.type);
  };

  applyPresentation = (command: EditorCommand): void => {
    if (!isPresentationCommand(command)) return;
    const t0 = performance.now();
    const same = this.state === this.base;
    this.base = applyPresentation(this.base, command);
    this.state = same ? this.base : applyPresentation(this.state, command);
    const wake = this.notify(command);
    if (command.type === "SET_PLAYHEAD") _storePerf.playheadWake = wake;
    if (perfProbeEnabled()) _syncPerfFlushTimer();
    _bumpStorePerf(command.type, performance.now() - t0);
  };

  replaceProjection(project: Project): void {
    const time = clampPlayheadToContent(project, project.ui.playheadTime);
    if (time !== project.ui.playheadTime) project = { ...project, ui: { ...project.ui, playheadTime: time } };
    this.base = project;
    this.state = project;
    this.batchDepth = 0;
    this.notify(null);
  }

  // Temporary geometry for pointer feedback. This is never committed as project truth.
  preview = (command: EditorCommand): void => {
    const p = this.state;
    switch (command.type) {
      case "MOVE_CLIP": {
        const { clipId, newStart, newTrackId } = command.payload;
        const clip = p.clips[clipId];
        if (!clip) return;
        this.state = { ...p, clips: { ...p.clips, [clipId]: {
          ...clip, trackId: newTrackId ?? clip.trackId,
          display: { from: newStart, to: newStart + clip.display.to - clip.display.from },
        } } };
        break;
      }
      case "TRIM_CLIP_EDGE": {
        const { clipId, edge, newTrim } = command.payload;
        const clip = this.base.clips[clipId];
        if (!clip) return;
        const rate = Math.max(0.0625, Number(clip.details.playbackRate ?? 1) * Number(clip.details.timeRemap ?? 100) / 100);
        const reversed = clip.details.reverse === true;
        const from = edge === "left" ? clip.display.from + (reversed
          ? (clip.trim.to - newTrim.to) : (newTrim.from - clip.trim.from)) / rate : clip.display.from;
        const to = edge === "right" ? clip.display.to + (reversed
          ? (clip.trim.from - newTrim.from) : (newTrim.to - clip.trim.to)) / rate : clip.display.to;
        this.state = { ...p, clips: { ...p.clips, [clipId]: { ...clip, display: { from, to }, trim: newTrim } } };
        break;
      }
      case "UPDATE_TRANSITION": {
        const { transitionId, changes } = command.payload;
        const transition = p.transitions[transitionId];
        if (!transition) return;
        this.state = { ...p, transitions: { ...p.transitions, [transitionId]: { ...transition, ...changes } } };
        break;
      }
      case "SET_KEYFRAME_TRACK": {
        const { clipId, property, track } = command.payload;
        this.state = { ...p, keyframesByClip: { ...p.keyframesByClip,
          [clipId]: { ...p.keyframesByClip[clipId], [property]: track } } };
        break;
      }
      case "ADD_TRACK": {
        const { track } = command.payload;
        const seq = p.sequences[p.rootSequenceId];
        if (!seq) return;
        this.state = { ...p, tracks: { ...p.tracks, [track.id]: track }, sequences: {
          ...p.sequences, [p.rootSequenceId]: { ...seq, trackIds: [...seq.trackIds, track.id] } } };
        break;
      }
      case "UPDATE_TRACK": {
        const { trackId, ...changes } = command.payload;
        const track = p.tracks[trackId];
        if (!track) return;
        this.state = { ...p, tracks: { ...p.tracks, [trackId]: { ...track, ...changes } } };
        break;
      }
      default: return;
    }
    this.notify(command);
  };

  clearPreview(): void {
    if (this.state === this.base) return;
    this.state = this.base;
    this.notify(null);
  }

  private notify(command: EditorCommand | null): number {
    const playheadOnly = command?.type === "SET_PLAYHEAD";
    const attribute = perfProbeEnabled();
    let wake = 0;
    for (const [l, entry] of playheadOnly ? this.playheadListeners : this.listeners) {
      const l0 = attribute ? performance.now() : 0;
      try { l(this.state, command); } catch (e) { console.error("[EngineStore]", e); }
      if (attribute) _recordListenerCost(entry.name, performance.now() - l0);
      wake++;
    }
    return wake;
  }

  // Gesture lifetime only. Undo and rollback are owned by the native store.
  isBatchOpen(): boolean { return this.batchDepth > 0; }
  beginBatch(): void { this.batchDepth++; }
  endBatch(_description?: string): void { this.batchDepth = Math.max(0, this.batchDepth - 1); }
  cancelBatch(_restore?: Project): void { this.batchDepth = Math.max(0, this.batchDepth - 1); this.clearPreview(); }
  captureForBatch(): Project { return this.state; }

}


export const engineStore = new EngineStore();
if (typeof window !== "undefined") {
  (window as any).__engineStore = engineStore;
}
export { EngineStore as EngineStoreClass };

