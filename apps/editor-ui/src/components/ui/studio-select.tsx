"use client";

/**
 * StudioSelect — the compact Radix select used by dense editor panels.
 *
 * Native <select> elements do not participate in the Studio menu portal,
 * keyboard typeahead or focus styling. This wrapper keeps the 28px control
 * rhythm of the inspector while reusing the canonical Radix primitive.
 */
import * as React from "react";
import { cn } from "@/lib/utils";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "./select";

export interface StudioSelectOption {
	value: string;
	label: React.ReactNode;
}

export interface StudioSelectProps {
	value: string;
	onChange: (value: string) => void;
	options: ReadonlyArray<StudioSelectOption>;
	/** Accessible name. Every panel select needs one because its visible label
	 * is rendered as a separate span. */
	ariaLabel: string;
	disabled?: boolean;
	className?: string;
}

export const StudioSelect: React.FC<StudioSelectProps> = ({
	value,
	onChange,
	options,
	ariaLabel,
	disabled,
	className,
}) => (
	<Select value={value} onValueChange={onChange} disabled={disabled}>
		<SelectTrigger
			size="sm"
			aria-label={ariaLabel}
			className={cn(
				"h-7 w-full min-w-0 border-white/10 bg-[#17191E] px-2 py-1 text-[11px] text-zinc-200 shadow-none",
				"hover:border-white/20 hover:bg-[#1C1F24] focus-visible:border-[#8B78D6] focus-visible:ring-[#8B78D6]/30",
				className,
			)}
		>
			<SelectValue />
		</SelectTrigger>
		<SelectContent>
			{options.map((option) => (
				<SelectItem key={option.value} value={option.value}>
					{option.label}
				</SelectItem>
			))}
		</SelectContent>
	</Select>
);

export default StudioSelect;
