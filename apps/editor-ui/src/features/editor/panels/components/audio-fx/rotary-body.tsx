/**
 * rotary-body.tsx — the recessed graphite knob body (presentational).
 * Pointer + tick ring + value arc. All interaction is injected by the parent.
 */

import React from "react";
import {
  SIZE_PX,
  START_DEG,
  END_DEG,
  SWEEP,
  valueToUnit,
  polar,
  arcPath,
  type RotaryScaling,
  type RotarySize,
} from "./rotary-scale";

export interface RotaryBodyProps {
  value: number;
  min: number;
  max: number;
  scaling: RotaryScaling;
  bipolar: boolean;
  size: RotarySize;
  disabled?: boolean;
  animated?: boolean;
  onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
  onWheel: (e: React.WheelEvent<HTMLDivElement>) => void;
  onKeyDown: (e: React.KeyboardEvent<HTMLDivElement>) => void;
  onDoubleClick: () => void;
  onContextMenu: (e: React.MouseEvent<HTMLDivElement>) => void;
}

export function RotaryBody({
  value,
  min,
  max,
  scaling,
  bipolar,
  size,
  disabled,
  animated,
  onPointerDown,
  onWheel,
  onKeyDown,
  onDoubleClick,
  onContextMenu,
}: RotaryBodyProps) {
  const px = SIZE_PX[size];
  const cx = px / 2;
  const cy = px / 2;
  const bodyR = px / 2 - 6;
  const trackR = px / 2 - 3;
  const unit = valueToUnit(value, min, max, scaling);
  const valueDeg = START_DEG + unit * SWEEP;
  const zeroUnit = bipolar ? valueToUnit(0, min, max, scaling) : null;
  const ticks = [];
  const tickCount = 27; // every 10°
  for (let i = 0; i <= tickCount; i++) {
    const deg = START_DEG + (i / tickCount) * SWEEP;
    const major = i % 5 === 0;
    const inner = trackR - (major ? 5 : 2.5);
    const p1 = polar(cx, cy, inner, deg);
    const p2 = polar(cx, cy, trackR, deg);
    const isZero = zeroUnit !== null && Math.abs(deg - (START_DEG + zeroUnit * SWEEP)) < 1;
    ticks.push(
      <line
        key={i}
        x1={p1.x}
        y1={p1.y}
        x2={p2.x}
        y2={p2.y}
        stroke={isZero ? "rgba(230,230,236,0.85)" : major ? "rgba(255,255,255,0.28)" : "rgba(255,255,255,0.13)"}
        strokeWidth={major ? 1.4 : 1}
      />,
    );
  }
  const arcFrom = bipolar ? START_DEG + (zeroUnit ?? 0) * SWEEP : START_DEG;
  const showArc = bipolar ? Math.abs(value) > 1e-9 : unit > 0.001;
  const pointer = polar(cx, cy, bodyR - 5, valueDeg);

  return (
    <div
      role="slider"
      tabIndex={disabled ? -1 : 0}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-disabled={disabled || undefined}
      className={`relative select-none touch-none outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60 rounded-full ${
        disabled ? "opacity-35 pointer-events-none" : "cursor-ns-resize"
      }`}
      style={{ width: px, height: px }}
      onPointerDown={onPointerDown}
      onWheel={onWheel}
      onKeyDown={onKeyDown}
      onDoubleClick={onDoubleClick}
      onContextMenu={onContextMenu}
    >
      <svg width={px} height={px} className="absolute inset-0">
        <defs>
          <radialGradient id={`rot-body-${px}`} cx="38%" cy="34%" r="75%">
            <stop offset="0%" stopColor="#33343B" />
            <stop offset="55%" stopColor="#232329" />
            <stop offset="100%" stopColor="#141419" />
          </radialGradient>
        </defs>
        {/* track */}
        <path d={arcPath(cx, cy, trackR, START_DEG, END_DEG)} fill="none" stroke="rgba(255,255,255,0.08)" strokeWidth={2.4} strokeLinecap="round" />
        {/* value arc */}
        {showArc && (
          <path
            d={arcPath(cx, cy, trackR, arcFrom, valueDeg)}
            fill="none"
            stroke="#A78BFA"
            strokeWidth={2.4}
            strokeLinecap="round"
          />
        )}
        {ticks}
        {/* recessed body */}
        <circle cx={cx} cy={cy} r={bodyR} fill={`url(#rot-body-${px})`} stroke="rgba(255,255,255,0.10)" strokeWidth={1} />
        <circle cx={cx} cy={cy} r={bodyR - 3.5} fill="none" stroke="rgba(0,0,0,0.55)" strokeWidth={1.4} />
        {/* pointer */}
        <line x1={cx} y1={cy} x2={pointer.x} y2={pointer.y} stroke="#E9E9EE" strokeWidth={2.1} strokeLinecap="round" />
        <circle cx={cx} cy={cy} r={2.1} fill="#0C0C0F" stroke="rgba(255,255,255,0.22)" strokeWidth={0.8} />
      </svg>
      {animated && (
        <div
          className="absolute rounded-full bg-[#34D399]"
          style={{ width: 5, height: 5, top: 1, right: 1, boxShadow: "0 0 0 2px rgba(52,211,153,0.25)" }}
          title="Automated (evaluated at playhead)"
        />
      )}
    </div>
  );
}
