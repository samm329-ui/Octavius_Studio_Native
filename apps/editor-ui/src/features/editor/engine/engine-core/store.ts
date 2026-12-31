import type {
  Project, Track, Clip, Sequence, Transition, Transform, AppliedEffect, Mask, ClipMasks,
  TimelineMarker, UIState, UploadedFile, MediaAsset, FontData, GlobalGradingState,
  SubscribeOptions
} from "./types";
import { MAX_HISTORY } from "./types";
import type { EditorCommand } from "./commands";
import { reducer } from "./reducer";
import { createEmptyProject } from "./factories";
import { dbg, dbgOnce } from "../../utils/debug-logger";
import { setStoreListeners } from "../../player/playback-resource-counters";
import { markSpan, perfProbeEnabled, publishPerfSection } from "../../render/perf-probe";
import { isBlockedDuringPreview, isPreviewModeActive } from "../../preview-mode";

// ─── History ──────────────────────────────────────────────────────────────────

interface SnapshotHistoryEntry {
  kind?: "snapshot";
  before: Project;
  /**
   * Recorded result of the command. Redo restores this snapshot instead of
   * re-executing the command, so history can never diverge from what the user
   * actually saw (F2).
   */
  after: Project;
  command: EditorCommand;
  description?: string;
}

interface ParamDiffHistoryEntry {
  kind: "param_diff";
  clipId: string;
  effectId: string;
  beforeParams: Record<string, unknown>;
  afterParams: Record<string, unknown>;
  command: EditorCommand;
  description?: string;
}

type HistoryEntry = SnapshotHistoryEntry | ParamDiffHistoryEntry;

/** D6: did the command change anything besides `ui` state? */
function isUiOnlyChange(before: Project, after: Project): boolean {
  const keys = new Set([...Object.keys(before), ...Object.keys(after)]);
  for (const key of keys) {
    if (key === "ui") continue;
    if (!Object.is((before as unknown as Record<string, unknown>)[key], (after as unknown as Record<string, unknown>)[key])) {
      return false;
    }
  }
  return true;
}

/**
 * D19: true only when the ENTIRE difference between `before` and `after` is
 * the params of one effect on one clip. The param-diff undo entry restores
 * nothing else, so it may only be used when nothing else changed.
 */
function onlyEffectParamsChanged(
  before: Project,
  after: Project,
  clipId: string,
  effectId: string,
): boolean {
  const normalize = (p: Project): string | null => {
    const c = p.clips?.[clipId];
    if (!c) return null;
    return JSON.stringify({
      ...p,
      clips: {
        ...p.clips,
        [clipId]: {
          ...c,
          appliedEffects: (c.appliedEffects ?? []).map((e) =>
            e.id === effectId ? { ...e, params: null } : e,
          ),
        },
      },
    });
  };
  const a = normalize(before);
  return a !== null && a === normalize(after);
}

// Web-build undo cap, pinned by tests/history-depth-contract.test.ts (Lock 2).
// Native authority uses 120 (octavius-core history.rs, user decision 2026-09-19).
// Change neither without a plan amendment.
// MAX_HISTORY in types.ts

// ── Store dispatch-cost telemetry (playback-stall hunt) ─────────────────────
// composition renderMs proved React render is ~1-4ms while FRAME SKIP is
// 57-177ms. The next candidates are (a) the SET_PLAYHEAD store cascade — every
// dispatch synchronously runs the reducer PLUS every listener (one per
// useEngineSelector component + direct subscribers) — and (b) the media clock.
// This block measures the FULL synchronous dispatch cost (reducer + all
// listeners) and the active listener count, summed into a 1s window summary
// logged only while playback actually dispatches (heavy traffic).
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
  private past: HistoryEntry[] = [];
  private future: HistoryEntry[] = [];
  /**
   * D6: under native authority Rust owns undo/redo, so the local stacks are a
   * preview-only mirror and must not grow. Wired once at boot
   * (`editor.tsx`); web and tests keep recording.
   */
  private recordHistory = true;

  /** D6: enable/disable local history recording (authority is a bridge fact). */
  setHistoryRecording(record: boolean): void {
    this.recordHistory = record;
  }

  canRecordHistory(): boolean {
    return this.recordHistory;
  }
  /**
   * Listeners keyed by function identity (a Set's uniqueness) with the
   * attribution metadata as the value. A `Map` rather than a `Set` purely so
   * `dispatch` can name the listener it is timing.
   */
  private listeners = new Map<StoreListener, ListenerEntry>();
  private playheadSkip = new Set<StoreListener>();
  // The hot playhead path visits only subscribers that can observe it.
  // Keep Map iteration semantics, including subscriptions changed by a listener.
  private playheadListeners = new Map<StoreListener, ListenerEntry>();
  private batchDepth = 0;
  private batchBefore: Project | null = null;
  private batchCheckpoints: Project[] = [];

  constructor(initialState?: Project) {
    this.state = initialState ?? createEmptyProject();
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
    return () => {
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
    // Historical preview is read-only for EVERY caller, including direct
    // engineStore.dispatch users that bypass the facade.
    if (isBlockedDuringPreview(command.type)) return;
    // Disarmed path is a single boolean read and nothing else: no marks, no
    // per-listener timing, no timer bookkeeping.
    if (perfProbeEnabled()) {
      _syncPerfFlushTimer();
      markSpan(`store.dispatch:${command.type}`, () => this.runDispatch(command, opts));
      return;
    }
    this.runDispatch(command, opts);
  };

  private runDispatch(
    command: EditorCommand,
    opts?: { skipHistory?: boolean },
  ): void {
    const t0 = performance.now();
    const before = this.state;
    let effectBeforeParams: Record<string, unknown> | null = null;
    if (command.type === "UPDATE_EFFECT") {
      const clip = before.clips?.[command.payload.clipId];
      const eff = clip?.appliedEffects?.find((e: AppliedEffect) => e.id === command.payload.effectId);
      if (eff?.params) {
        effectBeforeParams = { ...(eff.params as Record<string, unknown>) };
      }
    }

    const next = reducer(this.state, command);
    if (next === this.state) return;

    // A loaded project owns a new batch lifetime. An old gesture's later
    // cancellation must not restore the outgoing project.
    if (command.type === "LOAD_PROJECT") {
      this.batchDepth = 0;
      this.batchBefore = null;
      this.batchCheckpoints = [];
    }

    // Undo/Redo history must only contain timeline/document mutations.
    // Transient runtime/UI state (export progress, modal visibility), pure
    // selection state, and playhead moves are never undoable — otherwise
    // Undo would walk back through export progress snapshots, treat a
    // selection change as an edit, or (worst) fill the entire MAX_HISTORY
    // window with scrub positions so real edits become un-undoable.
    const isNonTimelineUI =
      command.type === "SET_EXPORT_STATE" ||
      command.type === "SET_SELECTION" ||
      command.type === "SET_PLAYHEAD";
    // D6: a command that changed ONLY `ui` state (zoom, tool, marks, layout)
    // is not an edit. The explicit list above names the original offenders;
    // this rule covers the class without another list to keep in sync.
    if (
      this.recordHistory &&
      !opts?.skipHistory &&
      this.batchDepth === 0 &&
      !isNonTimelineUI &&
      !isUiOnlyChange(this.state, next)
    ) {
      if (command.type === "UPDATE_EFFECT" && effectBeforeParams) {
        const nextClip = next.clips?.[command.payload.clipId];
        const nextEff = nextClip?.appliedEffects?.find((e: AppliedEffect) => e.id === command.payload.effectId);
        const afterParams = nextEff?.params ? { ...(nextEff.params as Record<string, unknown>) } : {};
        this.past.push({
          kind: "param_diff",
          clipId: command.payload.clipId,
          effectId: command.payload.effectId,
          beforeParams: effectBeforeParams,
          afterParams,
          command,
        });
      } else {
        this.past.push({ before, after: next, command });
      }
      if (this.past.length > MAX_HISTORY) this.past.shift();
      this.future = [];
    }

    this.state = next;
    // Playhead-only notifications: SET_PLAYHEAD changes ONLY ui.playheadTime
    // (never clips/tracks/selection), so listeners that provably don't read it
    // opt out via subscribe(..., { skipPlayhead: true }). This keeps the 100+
    // structural useEngineSelector subscribers from being woken on every
    // playback tick (the store-cascade hot spot) without changing their
    // behavior. The store-push rate is set by the shared 100 ms budget in
    // `player/live-playhead.ts` (`STORE_INTERVAL_MS`), not by this
    // file.
    const playheadWake = this.notify(command);
    _storePerf.playheadWake = command.type === "SET_PLAYHEAD" ? playheadWake : _storePerf.playheadWake;
    _bumpStorePerf(command.type, performance.now() - t0);
  }

  /**
   * Invoke every listener, honouring the playhead skip and (while the perf
   * probe is armed) timing each listener by name.
   *
   * One loop for dispatch, undo, redo and batch-cancel: the attribution has to
   * see every notification path, or a hot path with its own loop would be
   * invisible to the probe. Returns how many listeners ran.
   */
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

  isBatchOpen(): boolean { return this.batchDepth > 0; }

  /** Completed local-only edits. Stage with the existing reducer before any
   * notification, then close history before subscribers can re-enter.
   */
  applyOwnedLocalBatch(
    commands: readonly EditorCommand[], description: string, verify: (project: Project) => boolean,
  ): boolean {
    if (!this.recordHistory || this.batchDepth !== 0 || !commands.length) return false;
    const allowed = new Set(["TRIM_CLIP", "DELETE_CLIP", "ADD_CLIP", "LINK_CLIPS", "MOVE_CLIP"]);
    let next = this.state;
    try {
      for (const command of commands) {
        if (!allowed.has(command.type) || isBlockedDuringPreview(command.type)) return false;
        const result = reducer(next, command);
        if (result === next) return false;
        next = result;
      }
      if (!verify(next)) return false;
    } catch {
      return false;
    }
    this.beginBatch();
    this.state = next;
    this.endBatch(description);
    this.notify(null);
    return true;
  }

  beginBatch(): void {
    if (this.batchDepth === 0) this.batchBefore = this.state;
    else this.batchCheckpoints.push(this.state);
    this.batchDepth++;
  }

  endBatch(description?: string): void {
    if (this.batchDepth <= 0) return;
    this.batchDepth--;
    if (this.batchDepth > 0) this.batchCheckpoints.pop();
    if (this.batchDepth === 0 && this.batchBefore && this.batchBefore !== this.state) {
      let diffEntry: HistoryEntry | null = null;
      // The param-diff shortcut restores ONLY the effect's params — it cannot
      // see keyframesByClip. If this batch touched keyframes, falling back to a
      // full snapshot is mandatory: collapsing to param_diff would silently
      // orphan the keyframe track on undo (the lumetri-undo regression class).
      const keyframesTouched =
        this.batchBefore.keyframesByClip !== this.state.keyframesByClip;
      const beforeClips = this.batchBefore.clips || {};
      const afterClips = this.state.clips || {};
      const clipKeys = Object.keys(afterClips);
      if (!keyframesTouched) {
        if (Object.keys(beforeClips).length === clipKeys.length) {
        let changedClipId: string | null = null;
        let multiple = false;
        for (const cid of clipKeys) {
          if (beforeClips[cid] !== afterClips[cid]) {
            if (changedClipId !== null) { multiple = true; break; }
            changedClipId = cid;
          }
        }
        if (!multiple && changedClipId) {
          const bClip = beforeClips[changedClipId];
          const aClip = afterClips[changedClipId];
          const bEffects = bClip.appliedEffects || [];
          const aEffects = aClip.appliedEffects || [];
          if (bEffects.length === aEffects.length) {
            let changedEffIdx = -1;
            for (let i = 0; i < aEffects.length; i++) {
              if (bEffects[i] !== aEffects[i]) {
                if (changedEffIdx !== -1) { changedEffIdx = -2; break; }
                changedEffIdx = i;
              }
            }
            if (changedEffIdx >= 0) {
              const bEff = bEffects[changedEffIdx];
              const aEff = aEffects[changedEffIdx];
              if (bEff.id === aEff.id && bEff.kind === aEff.kind) {
                diffEntry = {
                  kind: "param_diff",
                  clipId: changedClipId,
                  effectId: aEff.id,
                  beforeParams: (bEff.params ?? {}) as Record<string, unknown>,
                  afterParams: (aEff.params ?? {}) as Record<string, unknown>,
                  command: {
                    type: "UPDATE_EFFECT",
                    payload: {
                      clipId: changedClipId,
                      effectId: aEff.id,
                      params: (aEff.params ?? {}) as Record<string, unknown>,
                    },
                  },
                  description,
                };
              }
            }
          }
        }
      }
      }

      // D19: the param-diff shortcut restores ONLY this effect's params. It is
      // valid only when nothing else in the project changed during the batch;
      // otherwise undo would silently drop the other edit.
      if (
        diffEntry &&
        diffEntry.kind === "param_diff" &&
        !onlyEffectParamsChanged(
          this.batchBefore,
          this.state,
          diffEntry.clipId,
          diffEntry.effectId,
        )
      ) {
        diffEntry = null;
      }

      // D6: under native authority Rust owns the undo stack; the local one is
      // a preview mirror and must not grow (a stale local undo could restore a
      // project Rust has already superseded).
      if (this.recordHistory) {
        this.past.push(
          diffEntry ?? {
            before: this.batchBefore,
            after: this.state,
            command: { type: "LOAD_PROJECT", payload: { project: this.state } },
            description,
          }
        );
        if (this.past.length > MAX_HISTORY) this.past.shift();
        this.future = [];
      }
      this.batchBefore = null;
    }
    if (this.batchDepth === 0) this.batchBefore = null;
  }

  /**
   * Abort the current batch without pushing a history entry.
   * If `restore` is provided, state is rolled back to `restore` (normally
   * the snapshot from `beginBatch`). Used by curve editor Revert while a
   * batch is open for live preview.
   */
  cancelBatch(restore?: Project): void {
    if (this.batchDepth <= 0) return;
    // Restore the nested entry state without consuming the outer snapshot.
    this.batchDepth--;
    const checkpoint = this.batchDepth > 0 ? this.batchCheckpoints.pop() : undefined;
    if (restore) this.state = checkpoint ?? restore;
    if (this.batchDepth === 0) this.batchBefore = null;
    if (restore) {
      this.notify(null);
    }
  }

  /** Snapshot of current state for batch abort (opaque to caller). */
  captureForBatch(): Project { return this.state; }

  /**
   * Read-only preview of the most recent history entries, newest first.
   * Entries expose their command type and (when set) description — never the
   * Project snapshot itself. Used by panels that surface recent edits without
   * becoming a second undo engine.
   */
  getRecentHistory(limit = 5): { commandType: string; description?: string; detail?: string }[] {
    const out: { commandType: string; description?: string; detail?: string }[] = [];
    const past = this.past;
    for (let i = past.length - 1; i >= 0 && out.length < limit; i--) {
      const entry = past[i];
      const cmd: any = (entry as any).command;
      // Peel a human bit of detail out of common payloads when present.
      let detail: string | undefined;
      const p = cmd?.payload ?? {};
      if (typeof p.effect?.kind === "string") detail = p.effect.kind;
      else if (typeof p.kind === "string") detail = p.kind;
      else if (typeof p.trackId === "string") detail = "track";
      else if (typeof p.clipId === "string") detail = "clip";
      out.push({
        commandType: typeof cmd?.type === "string" ? cmd.type : "EDIT",
        description: typeof entry.description === "string" ? entry.description : undefined,
        detail,
      });
    }
    return out;
  }

  get canUndo(): boolean { return this.past.length > 0; }
  get canRedo(): boolean { return this.future.length > 0; }

  /**
   * Drop both history stacks without touching state. Native-authority
   * hydrates (undo/redo/paste/open in the shell) call this after applying
   * the Rust truth locally: the TS stacks describe edits the native store
   * has already superseded, and keeping them would let a later local
   * undo restore a state neither store owns anymore.
   */
  resetHistory(): void {
    if (isPreviewModeActive()) return;
    this.past = [];
    this.future = [];
  }

  undo(): void {
    if (isPreviewModeActive()) return;
    if (!this.past.length) return;
    const entry = this.past[this.past.length - 1];
    this.past.pop();
    this.future.unshift(entry);
    if (entry.kind === "param_diff") {
      this.state = reducer(this.state, {
        type: "UPDATE_EFFECT",
        payload: {
          clipId: entry.clipId,
          effectId: entry.effectId,
          params: entry.beforeParams,
        },
      });
    } else {
      this.state = entry.before;
    }
    this.notify(null);
  }

  redo(): void {
    if (isPreviewModeActive()) return;
    if (!this.future.length) return;
    const entry = this.future[0];
    this.future.shift();
    if (entry.kind === "param_diff") {
      const next = reducer(this.state, {
        type: "UPDATE_EFFECT",
        payload: {
          clipId: entry.clipId,
          effectId: entry.effectId,
          params: entry.afterParams,
        },
      });
      // Declined (e.g. the effect no longer exists): consume the redo but do
      // not push a phantom undo entry (F3).
      if (next === this.state) {
        this.notify(null);
        return;
      }
      this.past.push(entry);
      this.state = next;
    } else {
      this.past.push(entry);
      this.state = entry.after;
    }
    if (this.past.length > MAX_HISTORY) this.past.shift();
    this.notify(entry.command);
  }
}


export const engineStore = new EngineStore();
if (typeof window !== "undefined") {
  (window as any).__engineStore = engineStore;
}
export { EngineStore as EngineStoreClass };

