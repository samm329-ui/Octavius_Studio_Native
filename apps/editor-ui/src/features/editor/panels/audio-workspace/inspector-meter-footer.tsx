"use client";

/**
 * inspector-meter-footer.tsx — the inspector's always-visible post-rack meter
 * strip. LIVE tap, 120 ms poll, calm styling (no glow).
 */

import React, { useEffect, useState } from "react";
import { pollNativeMeter } from "../../player/lib/native-meter-tick";

export function MeterFooter({ clipId }: { clipId: string | null }) {
  const [db, setDb] = useState({ left: -60, right: -60 });

  useEffect(() => {
    let alive = true;
    const id = window.setInterval(async () => {
      if (!alive) return;
      const frame = await pollNativeMeter();
      if (!alive) return;
      if (frame?.hasSignal) {
        setDb({
          left: Math.max(-60, Math.min(0, frame.leftPeakDb)),
          right: Math.max(-60, Math.min(0, frame.rightPeakDb)),
        });
      } else {
        setDb({ left: -60, right: -60 });
      }
    }, 120);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [clipId]);

  const h = (v: number) => ((v + 60) / 60) * 100;

  return (
    <div className="flex-none border-t border-border/40 bg-[#0C0E14] px-2 py-1.5 select-none">
      <div className="flex items-center justify-between text-[7px] uppercase tracking-widest text-muted-foreground/60">
        <span>Post-rack output</span>
        <span className="font-mono text-[6.5px]">LIVE TAP</span>
      </div>
      <div className="flex items-center gap-1.5 mt-1">
        {([["L", db.left], ["R", db.right]] as const).map(([label, v]) => (
          <React.Fragment key={label}>
            <span className="text-[7px] text-muted-foreground/50 w-2">{label}</span>
            <div className="h-1.5 flex-1 rounded-full bg-[#07080B] overflow-hidden">
              <div
                className="h-full bg-gradient-to-r from-[#22C55E] via-[#EAB308] to-[#EF4444] transition-[width] duration-100"
                style={{ width: `${h(v)}%` }}
              />
            </div>
            <span className="text-[6.5px] font-mono text-foreground/70 w-7 text-right">
              {v <= -59.5 ? "-∞" : v.toFixed(0)}
            </span>
          </React.Fragment>
        ))}
      </div>
    </div>
  );
}
