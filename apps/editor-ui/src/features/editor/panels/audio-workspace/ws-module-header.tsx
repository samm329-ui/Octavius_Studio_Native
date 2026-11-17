"use client";

/**
 * ws-module-header.tsx — one consistent header for every console module.
 * ─────────────────────────────────────────────────────────────────────────────
 * Power toggle (real slot bypass), module title, optional status/right slot.
 * Replaces the per-module "◉" glyph buttons with a single, predictable
 * control: icon-only power at 24px, accent when the slot is engaged, muted
 * when bypassed. No decorative indicators.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { Power } from "lucide-react";

export function ModuleHeader({
	title,
	titleSlot,
	enabled,
	onToggle,
	onToggleTitle,
	children,
}: {
	title: string;
	/** Replaces the static title node (e.g. an integrated processor selector). */
	titleSlot?: React.ReactNode;
	/** Real DSP slot state. undefined ⇒ module has no bypass (display-only). */
	enabled?: boolean;
	onToggle?: () => void;
	onToggleTitle?: { on: string; off: string };
	/** Right-aligned slot: GR meter, selector, format label, etc. */
	children?: React.ReactNode;
}) {
	const interactive = typeof onToggle === "function";
	const isOn = enabled ?? true;
	return (
		<div className="h-10 flex-none flex items-center gap-2 px-2.5 border-b border-[#20222D] select-none">
			{interactive ? (
				<button
					type="button"
					onClick={onToggle}
					title={isOn ? onToggleTitle?.off ?? "Bypass module" : onToggleTitle?.on ?? "Enable module"}
					aria-pressed={isOn}
					aria-label={title}
					className={cn(
						"flex-none w-6 h-6 rounded-md flex items-center justify-center transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60",
						isOn
							? "text-[#A78BFA] bg-[rgba(167,139,250,0.14)]"
							: "text-[#5C606E] hover:text-[#858A99]",
					)}
				>
					<Power className="w-3.5 h-3.5" strokeWidth={2} />
				</button>
			) : null}
			{titleSlot ?? (
				<span className="text-[11px] font-medium text-[#E7E8EF] truncate leading-none">
					{title}
				</span>
			)}
			{children ? <div className="ml-auto flex-none flex items-center gap-1.5">{children}</div> : null}
		</div>
	);
}
