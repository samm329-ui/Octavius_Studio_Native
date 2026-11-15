/**
 * audio-parameter-meter.tsx — AudioParameterMeter.
 *
 * Segmented horizontal bar (24 segments) showing a normalized parameter
 * value with hardware-style zonation: violet in the working range, amber
 * approaching the limit, red at the extreme. Purely presentational.
 */

import React from "react";

const SEGMENTS = 24;

export function AudioParameterMeter({
  value,
  min,
  max,
  label,
  unit,
  format,
}: {
  value: number;
  min: number;
  max: number;
  label?: string;
  unit?: string;
  format?: (v: number) => string;
}) {
  const norm = max > min ? Math.max(0, Math.min(1, (value - min) / (max - min))) : 0;
  const lit = Math.round(norm * SEGMENTS);
  const text = format
    ? format(value)
    : `${value >= 100 ? value.toFixed(0) : Math.abs(value) >= 10 ? value.toFixed(1) : value.toFixed(2)}${unit ? ` ${unit}` : ""}`;

  return (
    <div className="flex flex-col gap-0.5 min-w-[150px]">
      {(label || text) && (
        <div className="flex items-center justify-between gap-2 px-0.5">
          <span className="text-[8px] uppercase tracking-[0.14em] text-muted-foreground/70">
            {label}
          </span>
          <span className="text-[9px] font-mono text-[#D6D6DE]" style={{ fontVariantNumeric: "tabular-nums" }}>
            {text}
          </span>
        </div>
      )}
      <div
        className="flex gap-[2px] h-[9px] items-stretch"
        role="meter"
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        aria-label={label}
      >
        {Array.from({ length: SEGMENTS }, (_, i) => {
          const active = i < lit;
          const frac = (i + 1) / SEGMENTS;
          const color =
            frac > 0.92
              ? active
                ? "bg-[#EF4444]"
                : "bg-[#EF4444]/15"
              : frac > 0.78
                ? active
                  ? "bg-[#F59E0B]"
                  : "bg-[#F59E0B]/15"
                : active
                  ? "bg-[#A78BFA]"
                  : "bg-[#A78BFA]/12";
          return <div key={i} className={`flex-1 rounded-[1.5px] ${color} transition-colors duration-75`} />;
        })}
      </div>
    </div>
  );
}
