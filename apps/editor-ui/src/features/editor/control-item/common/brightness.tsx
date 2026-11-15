import { NumericField } from "@/components/ui/numeric-field";
import { Slider } from "@/components/ui/slider";
import { useState, useEffect } from "react";

const Brightness = ({
  value,
  onChange
}: {
  value: number;
  onChange: (v: number) => void;
}) => {
  // Create local state to manage opacity
  const [localValue, setLocalValue] = useState(value);

  // Update local state when prop value changes
  useEffect(() => {
    setLocalValue(value);
  }, [value]);

  return (
    <div className="flex gap-2">
      <div className="flex flex-1 items-center text-sm text-muted-foreground">
        Brightness
      </div>
      <div
        className="w-32"
        style={{
          display: "grid",
          gridTemplateColumns: "1fr 80px"
        }}
      >
        <NumericField
          className="w-[44px]"
          value={localValue}
          min={0}
          max={100}
          step={1}
          unit="%"
          ariaLabel="Brightness"
          onChange={(v) => {
            setLocalValue(v);
            onChange(v);
          }}
        />
        <Slider
          id="brightness"
          value={[localValue]} // Use local state for slider value
          onValueChange={(e) => {
            setLocalValue(e[0]); // Update local state
          }}
          onValueCommit={() => {
            onChange(localValue); // Propagate value to parent when user commits change
          }}
          min={0}
          max={100}
          step={1}
          aria-label="Brightness"
        />
      </div>
    </div>
  );
};

export default Brightness;
