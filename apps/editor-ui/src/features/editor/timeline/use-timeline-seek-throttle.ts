import { useRef } from "react";
import { useRafThrottle, type Throttled } from "@/hooks/use-raf-throttle";
import { isNativeShell } from "../bridge/native-event-bridge";

// Pointer moves can arrive at display rate. Each native seek invalidates the
// audio ring and reconstructs the DSP state. Limit intermediate requests while
// keeping the gesture owner's synchronous release seek exact.
export const NATIVE_DRAG_SEEK_INTERVAL_MS = 50;

export function shouldIssueTimelineSeek(lastIssuedAt: number | null, now: number, native: boolean): boolean {
  return !native || lastIssuedAt === null || now - lastIssuedAt >= NATIVE_DRAG_SEEK_INTERVAL_MS;
}

export function useTimelineSeekThrottle<A extends unknown[]>(
  callback: (...args: A) => void,
): Throttled<A> {
  const lastIssued = useRef<number | null>(null);
  return useRafThrottle((...args: A) => {
    const now = performance.now();
    if (!shouldIssueTimelineSeek(lastIssued.current, now, isNativeShell())) return;
    lastIssued.current = now;
    callback(...args);
  });
}
