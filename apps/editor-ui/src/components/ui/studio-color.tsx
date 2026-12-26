"use client";

/**
 * StudioColorChip / StudioHexInput — the one color control pair for inspector
 * panels. Previously Text, Background and Effects each carried their own copy
 * of the same popover and hybrid hex field, so fixes and focus treatment
 * diverged between panels.
 */
import ColorPicker from "@/components/color-picker";
import { Input } from "@/components/ui/input";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import { X } from "lucide-react";
import React, { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";

const HEX_COLOR = /^#[0-9A-Fa-f]{6}$/;

export interface ColorChipProps {
	value: string;
	onChange: (value: string) => void;
	/** Also the accessible name of the swatch button. */
	title: string;
}

export const ColorChip: React.FC<ColorChipProps> = ({ value, onChange, title }) => {
	const [open, setOpen] = useState(false);
	const [pendingValue, setPendingValue] = useState(value);

	const handleOpen = (isOpen: boolean) => {
		if (isOpen) setPendingValue(value);
		setOpen(isOpen);
	};

	const transparent = !value || value === "transparent";

	return (
		<Popover open={open} onOpenChange={handleOpen}>
			<PopoverTrigger asChild>
				<button
					type="button"
					title={title}
					aria-label={title}
					className="h-7 w-7 flex-none rounded border border-white/20 outline-none transition-colors hover:border-white/40 focus-visible:ring-2 focus-visible:ring-[#8B78D6]/60"
					style={{
						background: transparent
							? "repeating-conic-gradient(#808080 0% 25%, transparent 0% 50%) 50% / 6px 6px"
							: value,
					}}
				/>
			</PopoverTrigger>
			<PopoverContent className="w-[260px] p-3" side="left" align="start">
				<div className="mb-2 flex items-center justify-between">
					<span className="text-xs font-medium">{title}</span>
					<button
						type="button"
						aria-label="Close color picker"
						onClick={() => setOpen(false)}
						className="rounded p-0.5 text-muted-foreground hover:bg-white/5 hover:text-white"
					>
						<X className="h-3 w-3" />
					</button>
				</div>
				<ColorPicker
					value={transparent ? "#000000" : pendingValue}
					format="hex"
					solid
					onChange={(next: string) => setPendingValue(next)}
					debounce={false}
				/>
				<div className="mt-3 flex justify-end gap-2 border-t border-border/30 pt-2">
					<button
						type="button"
						onClick={() => {
							setPendingValue(value);
							setOpen(false);
						}}
						className="h-7 rounded bg-white/5 px-3 text-[11px] text-zinc-300 transition-colors hover:bg-white/10"
					>
						Cancel
					</button>
					<button
						type="button"
						onClick={() => {
							onChange(pendingValue);
							setOpen(false);
						}}
						className="h-7 rounded bg-[#8B78D6] px-3 text-[11px] text-white transition-colors hover:bg-[#9A87E4]"
					>
						Apply
					</button>
				</div>
			</PopoverContent>
		</Popover>
	);
};

export const HexInput: React.FC<{
	value: string;
	onChange: (value: string) => void;
	ariaLabel?: string;
}> = ({ value, onChange, ariaLabel }) => {
	const [local, setLocal] = useState(value);
	// Controlled hybrid: refresh on external edits (swatch, presets, undo)
	// without overwriting a partially typed value.
	const external = useRef(value);
	useEffect(() => {
		if (value !== external.current) {
			external.current = value;
			setLocal(value);
		}
	}, [value]);
	return (
		<Input
			value={local}
			aria-label={ariaLabel ?? "Hex color"}
			spellCheck={false}
			autoComplete="off"
			onChange={(event) => {
				const next = event.target.value;
				setLocal(next);
				if (HEX_COLOR.test(next)) {
					external.current = next;
					onChange(next);
				}
			}}
			onBlur={() => {
				if (!HEX_COLOR.test(local)) setLocal(value);
			}}
			className={cn(
				"h-7 w-full min-w-0 border-border/40 bg-zinc-900/40 px-1.5 font-mono text-[11px]",
			)}
		/>
	);
};
