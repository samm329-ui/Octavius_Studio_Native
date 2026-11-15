"use client";

/**
 * NumericField — the single inline numeric control used across the Inspector,
 * keyframe value editing, curves and audio effects.
 *
 * Design rules (Octavius Studio design system):
 *   - No permanently visible box: values read as plain right-aligned tabular
 *     numerals on transparent backgrounds.
 *   - Hover reveals a subtle elevated surface; focus shows a purple-tinted
 *     surface + thin purple border (interaction, not decoration).
 *   - Units are a secondary, fixed-width column so they never shift with the
 *     value length.
 *   - Horizontal drag scrubs the value (Shift = ×0.1, Alt/Option = ×10);
 *     click still places the cursor for exact typing; focus selects-all.
 *
 * All numeric rows in the app should compose THIS component — never a raw
 * bordered <input type="number">.
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/utils";

export interface NumericFieldProps {
  value: number;
  onChange: (v: number) => void;
  min?: number;
  max?: number;
  step?: number;
  /** Unit shown in the secondary column ("px", "%", "°", "dB"…). */
  unit?: string;
  ariaLabel?: string;
  disabled?: boolean;
  className?: string;
  /** Precision hint in decimals; derived from `step` when omitted. */
  precision?: number;
  onGestureBegin?: () => void;
  onGestureCommit?: () => void;
}

function precisionFromStep(step: number): number {
  const s = String(step);
  const dot = s.indexOf(".");
  return dot === -1 ? 0 : Math.min(4, s.length - dot - 1);
}

export const NumericField: React.FC<NumericFieldProps> = ({
  value,
  onChange,
  min = -Infinity,
  max = Infinity,
  step = 1,
  unit,
  ariaLabel,
  disabled = false,
  className,
  precision,
  onGestureBegin,
  onGestureCommit,
}) => {
  const inputRef = useRef<HTMLInputElement>(null);
  const scrubRef = useRef<{ startX: number; startVal: number; pointerId: number; active: boolean } | null>(null);
  const dirtyRef = useRef(false);
  const [draft, setDraft] = useState<string | null>(null);
  const digits = precision ?? precisionFromStep(step);

  const clamp = useCallback((v: number) => Math.min(max, Math.max(min, v)), [min, max]);
  const format = useCallback(
    (v: number) => {
      if (!Number.isFinite(v)) return "0";
      const rounded = clamp(v);
      return digits === 0 ? String(Math.round(rounded)) : rounded.toFixed(digits).replace(/\.?0+$/, "");
    },
    [clamp, digits],
  );

  // While scrubbing or typing, keep a draft; otherwise mirror the prop.
  const external = format(value);
  const shown = draft ?? external;

  const startGesture = useCallback(() => onGestureBegin?.(), [onGestureBegin]);
  const endGesture = useCallback(
    (changed: boolean) => {
      if (changed) onGestureCommit?.();
    },
    [onGestureCommit],
  );

  const onPointerDown = (e: React.PointerEvent<HTMLInputElement>) => {
    if (disabled || e.button !== 0) return;
    dirtyRef.current = false;
    startGesture();
    scrubRef.current = { startX: e.clientX, startVal: Number(shown) || 0, pointerId: e.pointerId, active: false };
  };
  const onPointerMove = (e: React.PointerEvent<HTMLInputElement>) => {
    const s = scrubRef.current;
    if (!s) return;
    const dx = e.clientX - s.startX;
    if (!s.active && Math.abs(dx) < 3) return;
    if (!s.active) {
      s.active = true;
      (e.currentTarget as HTMLElement).setPointerCapture(s.pointerId);
      // Collapse any text selection the drag initiated.
      try {
        const input = inputRef.current;
        if (input) input.setSelectionRange(input.value.length, input.value.length);
      } catch {
        /* noop */
      }
      inputRef.current?.blur();
      setDraft(null);
    }
    const factor = e.shiftKey ? 0.1 : e.altKey ? 10 : 1;
    dirtyRef.current = true;
    onChange(clamp(Math.round((s.startVal + dx * step * factor) / step) * step));
    e.preventDefault();
  };
  const onPointerUp = () => {
    const wasScrubbing = scrubRef.current?.active ?? false;
    scrubRef.current = null;
    endGesture(wasScrubbing);
  };
  const onPointerCancel = () => {
    scrubRef.current = null;
  };

  const handleBlur = () => {
    setDraft(null);
    endGesture(dirtyRef.current);
    dirtyRef.current = false;
  };

  const shownValue = useMemo(() => shown, [shown]);

  return (
    <div className={cn("flex min-w-0 items-center", className)}>
      <input
        ref={inputRef}
        type="number"
        inputMode="decimal"
        aria-label={ariaLabel}
        disabled={disabled}
        value={shownValue}
        step={step}
        min={Number.isFinite(min) ? min : undefined}
        max={Number.isFinite(max) ? max : undefined}
        onFocus={() => {
          setDraft(external);
          inputRef.current?.select();
        }}
        onChange={(e) => {
          setDraft(e.target.value);
          const v = parseFloat(e.target.value);
          if (!Number.isNaN(v)) {
            dirtyRef.current = true;
            onChange(clamp(v));
          }
        }}
        onBlur={handleBlur}
        onKeyDown={(e) => {
          if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
          if (e.key === "Escape") {
            setDraft(null);
            (e.currentTarget as HTMLInputElement).blur();
          }
        }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerCancel}
        className={cn(
          "h-7 w-full min-w-0 cursor-ew-resize rounded-[4px] border border-transparent bg-transparent px-1.5 text-right text-[11px] tabular-nums text-foreground/90 outline-none transition-[background-color,border-color,color]",
          "hover:bg-white/[0.04] hover:text-foreground",
          "focus:cursor-text focus:border-[rgba(167,139,250,0.55)] focus:bg-[rgba(167,139,250,0.08)] focus:text-foreground",
          "disabled:cursor-not-allowed disabled:text-white/30 disabled:hover:bg-transparent",
        )}
      />
      {unit ? (
        <span aria-hidden="true" className="w-6 shrink-0 select-none text-[9px] text-muted-foreground/70">
          {unit}
        </span>
      ) : null}
    </div>
  );
};

export default NumericField;
