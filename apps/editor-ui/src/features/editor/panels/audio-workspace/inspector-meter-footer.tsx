"use client";

/**
 * inspector-meter-footer.tsx — the inspector's always-visible post-rack meter
 * strip. LIVE tap, 120 ms poll. Flat segmented fill, no glow.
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
  const color = (v: number) =>
    v > -1 ? "#F06C72" : v > -9 ? "#E9B45B" : "#55D6A0";

  return (
    <div className="flex-none border-t border-[#20222D] bg-[#14151D] px-3 py-2 select-none">
      <div className="flex items-center justify-between">
        <span className="text-[8px] font-medium text-[#858A99]">Post-rack output</span>
        <span className="text-[8px] font-mono text-[#5C606E]">LIVE TAP</span>
      </div>
      <div className="flex items-center gap-1.5 mt-1.5">
        {([["L", db.left], ["R", db.right]] as const).map(([label, v]) => (
          <React.Fragment key={label}>
            <span className="text-[8px] font-mono text-[#5C606E] w-2">{label}</span>
            <div className="h-1.5 flex-1 rounded-sm bg-[#1B1E28] overflow-hidden">
              <div
                className="h-full transition-[width] duration-100"
                style={{ width: `${h(v)}%`, background: color(v) }}
              />
            </div>
            <span className="text-[8px] font-mono text-[#A9ACB9] w-6 text-right" style={{ fontVariantNumeric: "tabular-nums" }}>
              {v <= -59.5 ? "-∞" : v.toFixed(0)}
            </span>
          </React.Fragment>
        ))}
      </div>
    </div>
  );
}
