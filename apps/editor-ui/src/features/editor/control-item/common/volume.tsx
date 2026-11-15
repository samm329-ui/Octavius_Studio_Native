import { NumericField } from "@/components/ui/numeric-field";

import { Slider } from "@/components/ui/slider";
import { useEffect, useState } from "react";

const Volume = ({
  value,
  onChange
}: {
  value: number;
  onChange: (v: number) => void;
}) => {
  const [localValue, setLocalValue] = useState(value);

  useEffect(() => {
    setLocalValue(value);
  }, [value]);

  return (
    <div className="flex gap-1 items-center">
      <div className="text-[10px] text-muted-foreground w-12 shrink-0">Volume</div>
      <Slider
        value={[localValue]}
        onValueChange={(e) => setLocalValue(e[0])}
        onValueCommit={() => onChange(localValue)}
        max={100}
        step={1}
        className="flex-1 h-0.5"
      />
      <NumericField
        className="w-[48px] flex-none justify-end"
        value={localValue}
        min={0}
        max={100}
        step={1}
        unit="%"
        ariaLabel="Volume"
        onChange={(v) => {
          setLocalValue(v);
          onChange(v);
        }}
      />
    </div>
  );
};

export default Volume;
