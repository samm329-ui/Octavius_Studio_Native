/**
 * timeline-trim-handler.ts
 *
 * Implements clip edge trimming gesture (normal and ripple trim).
 */

import React from "react";
import { engineStore, type Clip } from "../engine/engine-core";
import { trimClipEdge } from "../engine/commands";
import { clipIsReversed, clipSourceRate } from "../engine/trim-logic";
import { isNativeShell } from "../bridge/native-event-bridge";
import { clipProjectionTarget, nativeProjectionTransactions } from "../bridge/native-projection-transactions";
import { commitProjectionBatch } from "../bridge/native-projection-commit";
import { isProjectSwitchInProgress } from "../bridge/project-switch";
import { getLastSeenNativeRevision } from "../bridge/native-revision-mirror";

interface StartClipTrimDragParams {
  clip: Clip;
  edge: "left" | "right";
  e: React.MouseEvent;
  pixelsPerMs: number;
  dispatch: (cmd: any) => void;
}

export function startClipTrimDrag({
  clip,
  edge,
  e,
  pixelsPerMs,
  dispatch,
}: StartClipTrimDragParams) {
  e.stopPropagation();
  e.preventDefault();
  if (isProjectSwitchInProgress()) return;
  const native = isNativeShell();
  const transaction = native ? nativeProjectionTransactions.begin(
    clipProjectionTarget(clip), getLastSeenNativeRevision(), "timeline", engineStore.getState().ui.activeTool === "rippleEdit",
  ) : null;
  const before = engineStore.captureForBatch();
  if (!native) engineStore.beginBatch();
  let lastCommand: ReturnType<typeof trimClipEdge> | null = null;
  const startClientX = e.clientX;
  const origTrim = { from: clip.trim.from, to: clip.trim.to };
  let raf = 0;
  let finished = false;
  let pending: {
    clipId: string;
    edge: "left" | "right";
    newTrim: { from: number; to: number };
    recovery: "soft" | "full";
    ripple: boolean;
  } | null = null;

  const flush = () => {
    raf = 0;
    if (!pending) return;
    const command = trimClipEdge(pending.clipId, pending.edge, pending.newTrim, {
        ripple: pending.ripple,
        recovery: pending.recovery,
      });
    if (transaction) {
      if (nativeProjectionTransactions.touch(transaction)) {
        lastCommand = command;
        engineStore.dispatch(command, { skipHistory: true });
      }
    } else dispatch(command);
    pending = null;
  };

  const onMove = (me: MouseEvent) => {
    if (finished) return;
    const st = engineStore.getState();
    const fps = st.sequences[st.rootSequenceId]?.fps ?? 30;
    const frameMs = 1000 / fps;
    const rawDelta = (me.clientX - startClientX) / pixelsPerMs;
    const deltaMs = Math.round(rawDelta / frameMs) * frameMs;
    // F-01: the drag delta is DISPLAY time; the source edge moves by
    // delta × rate, on the opposite source edge when reversed (display
    // head = source tail). Mirrors resolve_source_time's inverse.
    const srcDelta = deltaMs * clipSourceRate(clip);
    const reversed = clipIsReversed(clip);
    const edgeLeft = edge === "left";
    const movedFrom = edgeLeft !== reversed;
    const newTrim = movedFrom
      ? { from: origTrim.from + srcDelta, to: origTrim.to }
      : { from: origTrim.from, to: origTrim.to + srcDelta };
    pending = {
      clipId: clip.id,
      edge,
      newTrim,
      recovery: me.shiftKey ? "full" : "soft",
      ripple: st.ui.activeTool === "rippleEdit",
    };
    if (!raf) raf = requestAnimationFrame(flush);
  };

  const detach = () => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
    window.removeEventListener("blur", onUp);
    window.removeEventListener("keydown", onKeyDown, true);
  };
  const onUp = () => {
    if (finished) return;
    finished = true;
    detach();
    if (raf) {
      cancelAnimationFrame(raf);
      flush();
    }
    if (!transaction) {
      engineStore.endBatch("Trim clip");
      return;
    }
    const commit = async () => {
      try {
        if (lastCommand && nativeProjectionTransactions.isLatest(transaction)) {
          if (!await commitProjectionBatch(transaction, [lastCommand])) throw new Error("native trim was declined");
        }
      } catch (error) {
        console.error("[timeline] native trim failed", error);
      } finally {
        nativeProjectionTransactions.request(transaction.projectGeneration);
        nativeProjectionTransactions.settle(transaction);
      }
    };
    void commit();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || finished) return;
    event.preventDefault();
    event.stopPropagation();
    finished = true;
    detach();
    if (raf) cancelAnimationFrame(raf);
    pending = null;
    if (transaction) {
      nativeProjectionTransactions.cancel(transaction);
      nativeProjectionTransactions.request(transaction.projectGeneration);
      nativeProjectionTransactions.settle(transaction);
    } else engineStore.cancelBatch(before);
  };

  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  window.addEventListener("blur", onUp);
  window.addEventListener("keydown", onKeyDown, true);
}
