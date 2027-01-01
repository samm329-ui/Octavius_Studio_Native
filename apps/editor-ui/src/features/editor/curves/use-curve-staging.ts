"use client";

/**
 * use-curve-staging — committed vs staged (preview) curve (§1.11)
 *
 * Two states:
 *   committed — engine Project.keyframesByClip (what export sees)
 *   staged    — editor-local KeyframeTrack copy, previewed live via an open
 *               engine batch; Apply ends the batch as one HistoryEntry,
 *               Revert aborts the batch and restores committed.
 *
 * Preview is live because staged mutations update the live engine projection
 * (coalesced to ≤1 native write per animation frame), but history is not
 * pushed until Apply. This satisfies "drag → preview immediate → Apply
 * commits as one transaction".
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { engineStore } from "../engine/engine-core";
import { setKeyframeTrack } from "../engine/commands";
import { nativeContentRouter } from "../bridge/native-content-driver";
import { defaultUnifiedParamScheduler } from "../bridge/command-mailbox";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import { isNativeShell } from "../bridge/native-event-bridge";
import { nativeProjectionTransactions, type ProjectionTransaction } from "../bridge/native-projection-transactions";
import { getLastSeenNativeRevision } from "../bridge/native-revision-mirror";
import { commitProjectionBatch } from "../bridge/native-projection-commit";
import type { KeyframeTrack, Keyframe, InterpolationType, EasingPresetRef } from "../engine/keyframe-engine";
import {
  updateKeyframeHandle as applyHandle,
  updateKeyframePreset as applyPreset,
} from "../engine/keyframe-engine";
import { useKeyframeStore } from "../store/use-keyframe-store";

export interface CurveStagingAPI {
  /** Track that should be rendered (staged if present, else committed). */
  displayTrack: KeyframeTrack | undefined;
  /** True when staged diverges from committed. */
  hasStaged: boolean;
  /** Index of the active segment in displayTrack (0-based). */
  activePairIndex: number;
  setActivePairIndex: (i: number) => void;
  /** Drag one bezier handle — live preview, one transaction pending. */
  stageHandle: (keyframeId: string, side: "in" | "out", dx: number, dy: number) => void;
  /** Apply a preset to the active pair (or all pairs when eachPair). Staged, not yet committed. */
  stagePreset: (presetId: string, params?: Record<string, number>, applyToAllPairs?: boolean) => void;
  /** Update preset params for the active staged preset. */
  stagePresetParams: (params: Record<string, number>) => void;
  /** Update preset params for a specific pair index (Each Pair slider). */
  stagePresetParamsAt: (params: Record<string, number>, pairIndex: number) => void;
  /** Commit staged → engine history (one entry). */
  commit: (label?: string) => void;
  /** Discard staged and abort the open batch (no history entry). */
  revert: () => void;
  /** Reset to a snapshot of committed at staging start (used by Reset button). */
  resetToCommitted: () => void;
}

/**
 * Totally decoupled: knows only clipId + property, no tab/panel coupling.
 * The host (curve-tab.tsx or a future embedded KeyframePanel section) owns
 * where this hook is mounted.
 */
export function useCurveStaging(
  clipId: string | null,
  property: string | null,
): CurveStagingAPI {
  const store = useKeyframeStore();
  const committed = clipId && property ? store.getTrack(clipId, property) : undefined;

  // Local staged copy — null means "display committed"
  const [staged, setStaged] = useState<KeyframeTrack | null>(null);
  const stagedRef = useRef<KeyframeTrack | null>(null);
  const originalTrackRef = useRef<KeyframeTrack | undefined>(undefined);
  const [activePairIndex, setActivePairIndex] = useState(0);

  // Keep ref in sync (fixes stale closure for handle drag + Each Pair multi-write)
  useEffect(() => { stagedRef.current = staged; }, [staged]);

  // Keep staged in sync when committed changes externally (undo/load) and we're not mid-batch
  const batchOpenRef = useRef(false);
  const batchBeforeRef = useRef<ReturnType<typeof engineStore.captureForBatch> | null>(null);
  const transactionRef = useRef<ProjectionTransaction | null>(null);

  const discardNativeDraft = useCallback(() => {
    const transaction = transactionRef.current;
    if (!transaction) return;
    transactionRef.current = null;
    nativeProjectionTransactions.cancel(transaction);
    nativeProjectionTransactions.request(transaction.projectGeneration);
    nativeProjectionTransactions.settle(transaction);
  }, []);

  const writeTrack = useCallback((track: KeyframeTrack) => {
    if (!clipId || !property) return;
    const transaction = transactionRef.current;
    if (transaction) {
      if (nativeProjectionTransactions.touch(transaction)) {
        engineStore.preview(setKeyframeTrack(clipId, property, track));
      }
    } else {
      void dispatchEditorCommand(setKeyframeTrack(clipId, property, track)).catch(console.error);
    }
  }, [clipId, property]);

  const mirrorNativeBatch = useCallback((operation: Promise<unknown>, action: string) => {
    void operation
      .then((result) => {
        if (result === false) {
          throw new Error(`native reducer declined ${action}`);
        }
      })
      .catch((error: unknown) => {
        console.error(`[curve-staging] native ${action} failed`, error);
      });
  }, []);

  // When clip/property changes, reset staging
  useEffect(() => {
    setStaged(null);
    setActivePairIndex(0);
    // Abort any open batch from previous property
    if (batchOpenRef.current) {
      if (transactionRef.current) discardNativeDraft();
      else {
        engineStore.cancelBatch(batchBeforeRef.current ?? undefined);
        mirrorNativeBatch(nativeContentRouter.batchCancel(true), "batch cancel");
      }
      batchOpenRef.current = false;
      batchBeforeRef.current = null;
    }
  }, [clipId, property, mirrorNativeBatch, discardNativeDraft]);

  // Open a batch on first staged mutation; keep it open until commit/revert
  const ensureBatch = useCallback(() => {
    if (!batchOpenRef.current) {
      originalTrackRef.current = committed;
      if (isNativeShell() && clipId && property) {
        transactionRef.current = nativeProjectionTransactions.begin(
          `keyframe:${clipId}:${property}`, getLastSeenNativeRevision(),
        );
      } else {
        batchBeforeRef.current = engineStore.captureForBatch();
        engineStore.beginBatch();
        mirrorNativeBatch(nativeContentRouter.batchBegin(), "batch begin");
      }
      batchOpenRef.current = true;
    }
  }, [mirrorNativeBatch, clipId, property, committed]);

  const displayTrack = staged ?? committed;
  const hasStaged = staged !== null;

  // rAF-coalesced native track write. A handle drag emits dozens of staged
  // mutations per second; the native mirror gets at most one full-track write
  // per animation frame (the local staged state updates immediately either way).
  const pendingTrackRef = useRef<KeyframeTrack | null>(null);
  const rafRef = useRef<number | null>(null);
  const flushTrack = useCallback(() => {
    rafRef.current = null;
    const track = pendingTrackRef.current;
    pendingTrackRef.current = null;
    if (!track || !clipId || !property) return;
    writeTrack(track);
  }, [clipId, property, writeTrack]);

  const syncToEngine = useCallback(
    (track: KeyframeTrack) => {
      if (!clipId || !property) return;
      pendingTrackRef.current = track;
      if (rafRef.current == null) {
        rafRef.current = defaultUnifiedParamScheduler.schedule(flushTrack);
      }
    },
    [clipId, property, flushTrack],
  );

  // Flush the pending native write synchronously at commit / revert / unmount
  // so the batch these actions close always sees the final staged state.
  const flushSync = useCallback(() => {
    if (rafRef.current != null) {
      defaultUnifiedParamScheduler.cancel(rafRef.current);
      rafRef.current = null;
    }
    const track = pendingTrackRef.current;
    pendingTrackRef.current = null;
    if (track && clipId && property) {
      writeTrack(track);
    }
  }, [clipId, property, writeTrack]);

  const stageHandle = useCallback(
    (keyframeId: string, side: "in" | "out", dx: number, dy: number) => {
      const base = stagedRef.current ?? committed;
      if (!base) return;
      ensureBatch();
      const next = applyHandle(base, keyframeId, side, dx, dy);
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, ensureBatch, syncToEngine],
  );

  const stagePreset = useCallback(
    (presetId: string, params?: Record<string, number>, applyToAllPairs = false) => {
      const base = stagedRef.current ?? committed;
      if (!base || !clipId || !property) return;
      ensureBatch();
      const sorted = [...base.keyframes].sort((a, b) => a.time - b.time);
      const presetRef: EasingPresetRef = params ? { id: presetId, params } : { id: presetId };

      let next: typeof base = base;
      if (applyToAllPairs) {
        for (let i = 0; i < sorted.length - 1; i++) {
          next = applyPreset(next, sorted[i].id, presetRef);
        }
      } else {
        const idx = Math.max(0, Math.min(activePairIndex, sorted.length - 2));
        const leftId = sorted[idx]?.id;
        if (!leftId) return;
        next = applyPreset(base, leftId, presetRef);
      }
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, activePairIndex, clipId, property, ensureBatch, syncToEngine],
  );

  const stagePresetParams = useCallback(
    (params: Record<string, number>) => {
      const base = stagedRef.current ?? committed;
      if (!base) return;
      const sorted = [...base.keyframes].sort((a, b) => a.time - b.time);
      const idx = Math.max(0, Math.min(activePairIndex, sorted.length - 2));
      const left = sorted[idx];
      if (!left?.presetRef) return;
      ensureBatch();
      const next = applyPreset(base, left.id, { id: left.presetRef.id, params });
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, activePairIndex, ensureBatch, syncToEngine],
  );

  /** Apply preset params to a specific pair (used by Each Pair param updates). */
  const stagePresetParamsAt = useCallback(
    (params: Record<string, number>, pairIndex: number) => {
      const base = stagedRef.current ?? committed;
      if (!base) return;
      const sorted = [...base.keyframes].sort((a, b) => a.time - b.time);
      const left = sorted[pairIndex];
      if (!left?.presetRef) return;
      ensureBatch();
      const next = applyPreset(base, left.id, { id: left.presetRef.id, params });
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, ensureBatch, syncToEngine],
  );

  const commit = useCallback(
    (label = "curve edit") => {
      if (!batchOpenRef.current) return;
      flushSync();
      const transaction = transactionRef.current;
      const track = stagedRef.current;
      if (transaction && clipId && property) {
        transactionRef.current = null;
        const commitNative = async () => {
          try {
            if (track && nativeProjectionTransactions.isLatest(transaction)) {
              const edits = track.keyframes.flatMap(key => {
                const before = originalTrackRef.current?.keyframes.find(k => k.id === key.id);
                if (!before) return [];
                const patch: Record<string, unknown> = {};
                if (JSON.stringify(before.inHandle) !== JSON.stringify(key.inHandle) && key.inHandle) patch.inHandle = key.inHandle;
                if (JSON.stringify(before.outHandle) !== JSON.stringify(key.outHandle) && key.outHandle) patch.outHandle = key.outHandle;
                if (JSON.stringify(before.presetRef) !== JSON.stringify(key.presetRef)) patch.presetRef = key.presetRef ?? null;
                return Object.keys(patch).length ? [{
                  type: "EDIT_KEYFRAME" as const, payload: { clipId, property, keyframeId: key.id, patch },
                }] : [];
              });
              const applied = edits.length ? await commitProjectionBatch(transaction, edits) : true;
              if (applied !== true) throw new Error("native curve edit was declined");
            }
          } catch (error) {
            console.error("[curve-staging] native commit failed", error);
          } finally {
            nativeProjectionTransactions.request(transaction.projectGeneration);
            nativeProjectionTransactions.settle(transaction);
          }
        };
        void commitNative();
      } else {
        engineStore.endBatch(label);
        mirrorNativeBatch(nativeContentRouter.batchEnd(), "batch end");
      }
      batchOpenRef.current = false;
      batchBeforeRef.current = null;
      stagedRef.current = null;
      setStaged(null);
    },
    [mirrorNativeBatch, flushSync, clipId, property],
  );

  const revert = useCallback(() => {
    if (rafRef.current != null) {
      defaultUnifiedParamScheduler.cancel(rafRef.current);
      rafRef.current = null;
    }
    pendingTrackRef.current = null;
    if (!batchOpenRef.current) {
      stagedRef.current = null;
      setStaged(null);
      return;
    }
    if (transactionRef.current) discardNativeDraft();
    else {
      const before = batchBeforeRef.current;
      engineStore.cancelBatch(before ?? undefined);
      mirrorNativeBatch(nativeContentRouter.batchCancel(true), "batch cancel");
    }
    batchOpenRef.current = false;
    batchBeforeRef.current = null;
    stagedRef.current = null;
    setStaged(null);
  }, [mirrorNativeBatch, discardNativeDraft]);

  const resetToCommitted = useCallback(() => {
    if (!committed) return;
    ensureBatch();
    const clone: KeyframeTrack = JSON.parse(JSON.stringify(committed));
    stagedRef.current = clone;
    setStaged(clone);
    syncToEngine(committed);
  }, [committed, ensureBatch, syncToEngine]);

  // Abort batch on unmount
  useEffect(() => {
    return () => {
      if (rafRef.current != null) {
        defaultUnifiedParamScheduler.cancel(rafRef.current);
        rafRef.current = null;
      }
      pendingTrackRef.current = null;
      if (batchOpenRef.current) {
        if (transactionRef.current) discardNativeDraft();
        else {
          engineStore.cancelBatch(batchBeforeRef.current ?? undefined);
          mirrorNativeBatch(nativeContentRouter.batchCancel(true), "batch cancel");
        }
        batchOpenRef.current = false;
      }
    };
  }, [mirrorNativeBatch, discardNativeDraft]);

  return {
    displayTrack,
    hasStaged,
    activePairIndex,
    setActivePairIndex,
    stageHandle,
    stagePreset,
    stagePresetParams,
    stagePresetParamsAt: stagePresetParamsAt,
    commit,
    revert,
    resetToCommitted,
  };
}
