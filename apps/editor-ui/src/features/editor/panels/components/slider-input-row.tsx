"use client";

import { Slider } from "@/components/ui/slider";
import { RotateCcw } from "lucide-react";
import React from "react";
import { useRafThrottle } from "../../hooks/use-raf-throttle";
import { NumericField } from "@/components/ui/numeric-field";

/**
 * SliderInputRow
 *
 * Premium, consistent slider row used across all property sections.
 * Layout: [Label] --[ Slider ]-- [Numeric] [unit] [reset on hover]
 *
 * Visual rules:
 *   - Compact height so many rows fit in the panel
 *   - Reset button only visible on hover (kept in layout so width is stable)
 *   - Numeric control is the shared NumericField: no permanent box, hover
 *     reveals a subtle surface, focus shows the purple focus state, and the
 *     value scrubs horizontally (Shift = fine, Alt = coarse)
 */
export interface SliderInputRowProps {
	label: string;
	value: number;
	min: number;
	max: number;
	step?: number;
	unit?: string;
	defaultValue: number;
	onChange: (v: number) => void;
	onReset?: () => void;
	precision?: number;
	/** Optional left icon (kept for future use) */
	icon?: React.ReactNode;
}

export const SliderInputRow: React.FC<SliderInputRowProps> = ({
	label,
	value,
	min,
	max,
	step = 1,
	unit = "",
	defaultValue,
	onChange,
	onReset,
	precision = 2,
}) => {
	const hasChanged = Math.abs(value - defaultValue) > 0.001;

	// RAF-throttle the parent onChange so engine dispatches happen at
	// most once per animation frame instead of on every slider tick.
	const throttledOnChange = useRafThrottle((v: number) => {
		onChange(v);
	});

	return (
		<div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
			<span className="text-[10px] text-muted-foreground w-14 flex-none truncate">
				{label}
			</span>
			<div className="flex-1 min-w-0">
				<Slider
					value={[value]}
					min={min}
					max={max}
					step={step}
					onValueChange={([v]) => throttledOnChange(v)}
					className="h-0.5"
				/>
			</div>
			<NumericField
				className="w-[52px] flex-none justify-end"
				value={value}
				min={min}
				max={max}
				step={step}
				precision={precision}
				ariaLabel={label}
				onChange={onChange}
			/>
			{unit && (
				<span className="text-[9px] text-muted-foreground w-3 shrink-0">
					{unit}
				</span>
			)}
			{onReset ? (
				<button
					onClick={onReset}
					className={`shrink-0 w-4 h-4 flex items-center justify-center rounded transition-opacity ${
						hasChanged
							? "opacity-60 hover:opacity-100"
							: "opacity-0 group-hover:opacity-40"
					}`}
					title="Reset to default"
					type="button"
				>
					<RotateCcw className="w-2.5 h-2.5" />
				</button>
			) : (
				<span className="shrink-0 w-4" aria-hidden />
			)}
		</div>
	);
};

export default SliderInputRow;
