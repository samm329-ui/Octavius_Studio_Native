import { useCallback, useEffect, useRef } from "react";
import { engineStore } from "../engine/engine-core";
import { updateTransition } from "../engine/commands";
import { isNativeShell } from "../bridge/native-event-bridge";
import { isProjectSwitchInProgress } from "../bridge/project-switch";
import { nativeProjectionTransactions } from "../bridge/native-projection-transactions";
import { commitProjectionBatch } from "../bridge/native-projection-commit";
import { getLastSeenNativeRevision } from "../bridge/native-revision-mirror";

/** Each resize owns its draft and can publish only its own final command. */
export function useTransitionResize() {
  const cancelRef = useRef<(() => void) | null>(null);
  useEffect(() => () => { cancelRef.current?.(); }, []);
  return useCallback((startX: number, id: string, duration: number, direction: 1 | -1, pixelsPerMs: number) => {
    cancelRef.current?.();
    if (isProjectSwitchInProgress() || !(pixelsPerMs > 0)) return;
    const native = isNativeShell();
    const tx = nativeProjectionTransactions.begin(`transition:${id}`, getLastSeenNativeRevision());
    let last = duration;
    let done = false;
    const command = (value: number) => updateTransition(id, { durationMs: value });
    const preview = (value: number, opts = { skipHistory: true }) =>
      engineStore.dispatch(command(value), opts);
    const detach = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", finish);
      window.removeEventListener("blur", cancel);
      window.removeEventListener("keydown", key, true);
      if (cancelRef.current === cancel) cancelRef.current = null;
    };
    const move = (event: MouseEvent) => {
      if (!nativeProjectionTransactions.touch(tx)) return;
      last = Math.max(100, duration + direction * (event.clientX - startX) / pixelsPerMs);
      preview(last);
    };
    const cancel = () => {
      if (done) return;
      done = true;
      detach();
      const current = nativeProjectionTransactions.isLatest(tx);
      nativeProjectionTransactions.cancel(tx);
      if (current) {
        if (native) nativeProjectionTransactions.request(tx.projectGeneration);
        else preview(duration);
      }
      nativeProjectionTransactions.settle(tx);
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        cancel();
      }
    };
    const finish = () => {
      if (done) return;
      done = true;
      detach();
      if (!nativeProjectionTransactions.isLatest(tx) || last === duration) {
        nativeProjectionTransactions.settle(tx);
        return;
      }
      if (!native) {
        preview(duration);
        preview(last, { skipHistory: false });
        nativeProjectionTransactions.settle(tx);
        return;
      }
      void (async () => {
        try {
          if (!await commitProjectionBatch(tx, [command(last)])) throw new Error("Transition resize was declined");
        } catch (error) {
          console.error("[timeline] transition resize failed", error);
        } finally {
          nativeProjectionTransactions.request(tx.projectGeneration);
          nativeProjectionTransactions.settle(tx);
        }
      })();
    };
    cancelRef.current = cancel;
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", finish);
    window.addEventListener("blur", cancel);
    window.addEventListener("keydown", key, true);
  }, []);
}
