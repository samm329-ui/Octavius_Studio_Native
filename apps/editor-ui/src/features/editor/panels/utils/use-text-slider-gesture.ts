import { useCallback, useEffect, useRef, type PointerEventHandler } from "react";
import { textSliderSessions } from "./native-text-properties";
import { subscribeProjectSwitch } from "../../bridge/project-switch";

/** Close after the final RAF-throttled slider update has been delivered. */
export function useTextSliderGesture(selectionKey: string): PointerEventHandler<HTMLElement> {
  const pointer = useRef<number | null>(null);
  const scheduled = useRef<{ frame: number; timer: number; cancel: boolean } | null>(null);
  const close = useCallback(() => {
    const pending = scheduled.current;
    if (!pending) return;
    scheduled.current = null;
    cancelAnimationFrame(pending.frame);
    window.clearTimeout(pending.timer);
    pointer.current = null;
    void textSliderSessions.finish(pending.cancel);
  }, []);
  useEffect(() => {
    const end = (event: PointerEvent) => {
      if (pointer.current !== event.pointerId) return;
      if (scheduled.current) {
        if (event.type === "pointercancel") scheduled.current.cancel = true;
        return;
      }
      scheduled.current = {
        frame: requestAnimationFrame(close),
        timer: window.setTimeout(close, 150),
        cancel: event.type === "pointercancel",
      };
    };
    const blur = () => {
      if (pointer.current === null) return;
      if (scheduled.current) { scheduled.current.cancel = true; close(); }
      else { pointer.current = null; void textSliderSessions.finish(true); }
    };
    const unsubscribe = subscribeProjectSwitch(blur);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("blur", blur);
    return () => {
      unsubscribe();
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("blur", blur);
      blur();
    };
  }, [close, selectionKey]);
  return useCallback((event) => {
    if (event.button !== 0 || !(event.target instanceof Element) ||
        !event.target.closest('[data-slot="slider"]')) return;
    if (scheduled.current) close();
    if (pointer.current !== null) return;
    pointer.current = event.pointerId;
    textSliderSessions.begin();
  }, [close]);
}
