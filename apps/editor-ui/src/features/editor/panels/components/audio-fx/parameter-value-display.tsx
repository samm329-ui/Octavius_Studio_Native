/**
 * parameter-value-display.tsx — ParameterValueDisplay.
 *
 * Exact numerical readout for the rotary controls: click to type a value,
 * Enter/blur commits (clamped + quantized by the parent), Escape cancels.
 * Double-click resets. Shared by every rotary in the Audio Workspace.
 */

import React, { useEffect, useRef, useState } from "react";

/** Default unit-aware formatter used by the readout and exact entry. */
export function defaultFormatValue(v: number, unit?: string): string {
  const abs = Math.abs(v);
  const digits = abs >= 100 ? 0 : abs >= 10 ? 1 : 2;
  const formatted = v.toFixed(digits);
  return unit ? `${formatted} ${unit}` : formatted;
}

export function ParameterValueDisplay({
  value,
  min,
  max,
  unit,
  disabled,
  onCommit,
  onReset,
  format,
}: {
  value: number;
  min: number;
  max: number;
  unit?: string;
  disabled?: boolean;
  onCommit: (v: number) => void;
  onReset: () => void;
  format?: (v: number) => string;
}) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState("");
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  const commit = () => {
    setEditing(false);
    const parsed = Number.parseFloat(text.replace(/[^\d.+-]/g, ""));
    if (Number.isFinite(parsed)) onCommit(Math.max(min, Math.min(max, parsed)));
  };

  if (editing) {
    return (
      <input
        ref={inputRef}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          else if (e.key === "Escape") setEditing(false);
        }}
        className="w-16 bg-[#0B0B0E] border border-[#A78BFA]/50 rounded px-1 py-0.5 text-[10px] font-mono text-center text-[#C4B5FD] focus:outline-none"
        style={{ fontVariantNumeric: "tabular-nums" }}
      />
    );
  }

  return (
    <button
      type="button"
      disabled={disabled}
      onClick={() => {
        setText(value.toFixed(2));
        setEditing(true);
      }}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onReset();
      }}
      title="Click to type an exact value · double-click to reset"
      className="px-1 py-0.5 rounded text-[10px] font-mono text-[#D6D6DE] hover:text-white hover:bg-white/5 border border-transparent hover:border-white/10 min-w-[52px] text-center"
      style={{ fontVariantNumeric: "tabular-nums" }}
    >
      {format ? format(value) : defaultFormatValue(value, unit)}
    </button>
  );
}
