"use client";

import React, { useState, useCallback } from "react";
import { RotateCcw } from "lucide-react";
import { useRafThrottle } from "../../hooks/use-raf-throttle";
import { NumericField } from "@/components/ui/numeric-field";

interface SpeedControlProps {
  value: number;
  onChange: (value: number) => void;
  onReset: () => void;
}

const SpeedControl: React.FC<SpeedControlProps> = ({ value, onChange, onReset }) => {
  const [localValue, setLocalValue] = useState(value);

  React.useEffect(() => {
    setLocalValue(value);
  }, [value]);

  // RAF-throttle parent onChange to avoid engine dispatch on every mousemove.
  const throttledOnChange = useRafThrottle((v: number) => {
    onChange(v);
  });

  const handleChange = useCallback(
    (newVal: number) => {
      const clamped = Math.max(0, Math.min(5000, newVal));
      setLocalValue(clamped);
      throttledOnChange(clamped);
    },
    [throttledOnChange],
  );

  return (
    <div className="flex items-center gap-2 px-1.5 py-1">
      <span className="text-[10px] text-muted-foreground w-16 shrink-0">Speed</span>
      <span
        onWheel={(e) => {
          const delta = e.deltaY > 0 ? -10 : 10;
          const newSpeed = Math.max(0, Math.min(5000, localValue + delta));
          handleChange(newSpeed);
        }}
      >
        <NumericField
          className="w-[72px] flex-none"
          value={localValue}
          min={0}
          max={5000}
          step={1}
          unit="%"
          ariaLabel="Speed"
          onChange={handleChange}
        />
      </span>
      <button
        onClick={onReset}
        className="p-1 hover:bg-muted/30 rounded"
        title="Reset to normal speed"
      >
        <RotateCcw className="w-3 h-3" />
      </button>
    </div>
  );
};

export default SpeedControl;
