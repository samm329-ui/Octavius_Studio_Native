/**
 * use-track-tap.ts — live per-track measurement for meters.
 *
 * Polls the native session's per-track tap (worker-published at block
 * cadence) at ~30 Hz while `enabled`. Returns the latest frame or null
 * when the session/track is unavailable — callers treat null as "meter
 * dark" (hold last reading), never as silence.
 */

import { useEffect, useState } from "react";
import { pollTrackTap, type NativeMeterFrame } from "../../player/lib/native-meter-tick";

export interface TrackTapFrame {
  leftPeakDb: number;
  rightPeakDb: number;
  leftRmsDb: number;
  rightRmsDb: number;
  correlation: number | null;
  stereoWidth: number | null;
  balance: number | null;
  hasSignal: boolean;
  /** Per gain-reduction stage in the track chain: [effectId, dB]. */
  gr: Array<[string, number]>;
}

export function useTrackTap(trackId: string | null, enabled = true): TrackTapFrame | null {
  const [frame, setFrame] = useState<TrackTapFrame | null>(null);

  useEffect(() => {
    if (!trackId || !enabled) return;
    let raf = 0;
    let last = 0;
    let alive = true;
    const loop = (now: number) => {
      if (!alive) return;
      if (now - last >= 33) {
        last = now;
        void pollTrackTap(trackId).then((tap) => {
          if (!alive || !tap) return;
          setFrame({
            leftPeakDb: tap.leftPeakDb,
            rightPeakDb: tap.rightPeakDb,
            leftRmsDb: tap.leftRmsDb,
            rightRmsDb: tap.rightRmsDb,
            correlation: tap.correlation,
            stereoWidth: tap.stereoWidth,
            balance: tap.balance,
            hasSignal: tap.hasSignal,
            gr: tap.gr,
          });
        });
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => {
      alive = false;
      cancelAnimationFrame(raf);
    };
  }, [trackId, enabled]);

  return frame;
}

export type { NativeMeterFrame };
