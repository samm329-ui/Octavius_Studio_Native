/**
 * rotary-control.tsx — ProfessionalRotaryControl.
 *
 * Hardware-inspired rotary control for the Audio Workspace ONLY. Sliders
 * remain the default presentation elsewhere; the AudioFxCard switches to
 * this presentation under `presentation="rotary"`.
 *
 * Visual language: recessed graphite body, thin segmented value ring, violet
 * accent arc, pointer line, exact mono readout. No glow, no neon gradients.
 * The component owns NO parameter semantics and no gesture bookkeeping —
 * parents wire `onChange` + gesture hooks (editGestureBatch) exactly like the
 * slider rows do.
 */

import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  SIZE_PX,
  clamp,
  type RotaryScaling,
  type RotarySize,
} from "./rotary-scale";
import { RotaryBody } from "./rotary-body";
import { ParameterValueDisplay, defaultFormatValue } from "./parameter-value-display";

export type { RotaryScaling, RotarySize };
export { defaultFormatValue, ParameterValueDisplay };

export interface ProfessionalRotaryControlProps {
  label: string;
  value: number;
  /** Static/default value (double-click + context reset target). */
  defaultValue: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  scaling?: RotaryScaling;
  bipolar?: boolean;
  size?: RotarySize;
  disabled?: boolean;
  /** True when the displayed value comes from an evaluated keyframe lane. */
  animated?: boolean;
  onChange: (value: number) => void;
  /** Pointer-down / first wheel tick / keydown — open an undo batch. */
  onGestureBegin?: () => void;
  /** Pointer-up / wheel settle / keyup — close the undo batch. */
  onGestureEnd?: () => void;
  /** Right-click menu "Reset to default" (falls back to onChange(defaultValue)). */
  onReset?: () => void;
  /** Exact numeric entry commits go through this formatter's inverse. */
  formatValue?: (v: number) => string;
}

export function ProfessionalRotaryControl({
  label,
  value,
  defaultValue,
  min,
  max,
  step = (max - min) / 100,
  unit,
  scaling = "linear",
  bipolar = false,
  size = "regular",
  disabled,
  animated,
  onChange,
  onGestureBegin,
  onGestureEnd,
  onReset,
  formatValue,
}: ProfessionalRotaryControlProps) {
  const range = max - min;
  const dragRef = useRef<{ startY: number; startValue: number; pid: number } | null>(null);
  const wheelTimer = useRef<number | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const safeStep = step > 0 ? step : range / 100;
  const fineStep = safeStep / 10;

  const quantize = useCallback(
    (v: number) => {
      const clamped = clamp(v, min, max);
      if (safeStep > 0) {
        const steps = Math.round(clamped / safeStep);
        return clamp(steps * safeStep, min, max);
      }
      return clamped;
    },
    [min, max, safeStep],
  );

  const handlePointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (disabled) return;
      e.preventDefault();
      e.stopPropagation();
      (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
      dragRef.current = { startY: e.clientY, startValue: value, pid: e.pointerId };
      onGestureBegin?.();
      const onMove = (me: PointerEvent) => {
        const drag = dragRef.current;
        if (!drag) return;
        const pixels = drag.startY - me.clientY;
        const pxRange = range / 150;
        const scale = me.shiftKey ? 0.12 : 1;
        onChange(quantize(drag.startValue + pixels * pxRange * scale));
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove, true);
        window.removeEventListener("pointerup", onUp, true);
        window.removeEventListener("pointercancel", onUp, true);
        dragRef.current = null;
        onGestureEnd?.();
      };
      window.addEventListener("pointermove", onMove, true);
      window.addEventListener("pointerup", onUp, true);
      window.addEventListener("pointercancel", onUp, true);
    },
    [disabled, value, range, onChange, onGestureBegin, onGestureEnd, quantize],
  );

  const handleWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (disabled) return;
      e.preventDefault();
      e.stopPropagation();
      onGestureBegin?.();
      const direction = e.deltaY < 0 ? 1 : -1;
      const increment = e.shiftKey ? fineStep : e.ctrlKey ? safeStep * 10 : safeStep;
      onChange(quantize(value + direction * increment));
      if (wheelTimer.current !== null) window.clearTimeout(wheelTimer.current);
      wheelTimer.current = window.setTimeout(() => {
        wheelTimer.current = null;
        onGestureEnd?.();
      }, 150);
    },
    [disabled, value, safeStep, fineStep, onChange, onGestureBegin, onGestureEnd, quantize],
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (disabled) return;
      const big = e.shiftKey ? 10 : 1;
      let next: number | null = null;
      if (e.key === "ArrowUp" || e.key === "ArrowRight") next = value + safeStep * big;
      else if (e.key === "ArrowDown" || e.key === "ArrowLeft") next = value - safeStep * big;
      else if (e.key === "PageUp") next = value + safeStep * 10;
      else if (e.key === "PageDown") next = value - safeStep * 10;
      else if (e.key === "Home") next = min;
      else if (e.key === "End") next = max;
      else if (e.key === "0" && bipolar) next = 0;
      if (next === null) return;
      e.preventDefault();
      e.stopPropagation();
      onGestureBegin?.();
      onChange(quantize(next));
      onGestureEnd?.();
    },
    [disabled, value, safeStep, min, max, bipolar, onChange, onGestureBegin, onGestureEnd, quantize],
  );

  const resetToDefault = useCallback(() => {
    if (onReset) onReset();
    else onChange(quantize(defaultValue));
  }, [onReset, onChange, quantize, defaultValue]);

  const handleDoubleClick = useCallback(() => {
    if (disabled) return;
    onGestureBegin?.();
    resetToDefault();
    onGestureEnd?.();
  }, [disabled, onGestureBegin, onGestureEnd, resetToDefault]);

  const handleContextMenu = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (disabled) return;
      e.preventDefault();
      e.stopPropagation();
      setMenu({ x: e.clientX, y: e.clientY });
    },
    [disabled],
  );

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener("pointerdown", close, true);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close, true);
      window.removeEventListener("blur", close);
    };
  }, [menu]);

  const px = SIZE_PX[size];

  return (
    <div
      className="flex flex-col items-center gap-0.5 select-none"
      style={{ width: Math.max(px + 14, 72) }}
    >
      <RotaryBody
        value={value}
        min={min}
        max={max}
        scaling={scaling}
        bipolar={bipolar}
        size={size}
        disabled={disabled}
        animated={animated}
        onPointerDown={handlePointerDown}
        onWheel={handleWheel}
        onKeyDown={handleKeyDown}
        onDoubleClick={handleDoubleClick}
        onContextMenu={handleContextMenu}
      />
      <ParameterValueDisplay
        value={value}
        min={min}
        max={max}
        unit={unit}
        disabled={disabled}
        onCommit={(v) => {
          onGestureBegin?.();
          onChange(quantize(v));
          onGestureEnd?.();
        }}
        onReset={resetToDefault}
        format={formatValue}
      />
      <span
        className="text-[8px] font-semibold uppercase tracking-[0.14em] text-muted-foreground/80 text-center leading-tight max-w-[88px] truncate"
        title={label}
      >
        {label}
      </span>
      {menu && (
        <div
          className="fixed z-50 min-w-[168px] rounded-md border border-white/10 bg-[#171920] shadow-2xl py-1 text-[10.5px]"
          style={{ left: Math.min(menu.x, window.innerWidth - 180), top: Math.min(menu.y, window.innerHeight - 170) }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <button
            className="block w-full text-left px-2.5 py-1 hover:bg-[#A78BFA]/15 text-foreground/90"
            onClick={() => {
              setMenu(null);
              handleDoubleClick();
            }}
          >
            Reset to {defaultFormatValue(defaultValue, unit)}
          </button>
          <button
            className="block w-full text-left px-2.5 py-1 hover:bg-[#A78BFA]/15 text-foreground/90"
            onClick={() => {
              setMenu(null);
              onGestureBegin?.();
              onChange(quantize(min));
              onGestureEnd?.();
            }}
          >
            Set to minimum ({defaultFormatValue(min, unit)})
          </button>
          <button
            className="block w-full text-left px-2.5 py-1 hover:bg-[#A78BFA]/15 text-foreground/90"
            onClick={() => {
              setMenu(null);
              onGestureBegin?.();
              onChange(quantize(max));
              onGestureEnd?.();
            }}
          >
            Set to maximum ({defaultFormatValue(max, unit)})
          </button>
          <button
            className="block w-full text-left px-2.5 py-1 hover:bg-[#A78BFA]/15 text-foreground/90"
            onClick={() => {
              setMenu(null);
              void navigator.clipboard?.writeText(String(value)).catch(() => {});
            }}
          >
            Copy value
          </button>
          <button
            className="block w-full text-left px-2.5 py-1 hover:bg-[#A78BFA]/15 text-foreground/90"
            onClick={() => {
              setMenu(null);
              void navigator.clipboard?.readText().then((t) => {
                const parsed = Number.parseFloat(t);
                if (Number.isFinite(parsed)) {
                  onGestureBegin?.();
                  onChange(quantize(parsed));
                  onGestureEnd?.();
                }
              }).catch(() => {});
            }}
          >
            Paste value
          </button>
        </div>
      )}
    </div>
  );
}
