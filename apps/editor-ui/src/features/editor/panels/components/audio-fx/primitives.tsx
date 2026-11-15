"use client";

/**
 * panels/components/audio-fx/primitives.tsx
 * ─────────────────────────────────────────────────────────────────────────────
 * Reusable visual primitives for the Audio FX inspector (spec §60). Every
 * audio effect card is composed from THESE components — individual effects
 * supply data, never their own styling.
 *
 * Visual-only: geometry, spacing, colors and typography per the redesign spec.
 * No DSP, no param semantics, no state beyond local UI affordances.
 */

import { Input } from "@/components/ui/input";
import { Slider } from "@/components/ui/slider";
import { cn } from "@/lib/utils";
import {
	ChevronDown,
	ChevronRight,
	MoreVertical,
	RotateCcw,
} from "lucide-react";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { FX } from "./tokens";

// ─── FX badge (28×22 identity chip — NOT a toggle) ───────────────────────────

export const FxBadge: React.FC<{ muted?: boolean }> = ({ muted }) => (
	<span
		className="flex-none flex items-center justify-center rounded-[5px] text-[10px] font-semibold tracking-wide select-none"
		style={{
			width: 28,
			height: 22,
			background: muted ? "rgba(255,255,255,0.05)" : FX.accent.soft,
			border: `1px solid ${muted ? FX.border.secondary : FX.accent.softBorder}`,
			color: muted ? FX.text.disabled : FX.accent.bright,
		}}
	>
		FX
	</span>
);

// ─── Toggle switch (30×18 — the ONLY switch design) ──────────────────────────

export const FxToggle: React.FC<{
	checked: boolean;
	onChange: (v: boolean) => void;
	disabled?: boolean;
	title?: string;
}> = ({ checked, onChange, disabled, title }) => (
	<button
		type="button"
		role="switch"
		aria-checked={checked}
		title={title}
		disabled={disabled}
		onClick={(e) => {
			e.stopPropagation();
			if (!disabled) onChange(!checked);
		}}
		className="relative flex-none rounded-full transition-colors duration-150 disabled:opacity-40"
		style={{
			width: FX.size.toggleW,
			height: FX.size.toggleH,
			background: checked ? FX.accent.primary : "#272A32",
		}}
	>
		<span
			className="absolute top-[3px] rounded-full transition-[left] duration-150"
			style={{
				width: FX.size.thumb,
				height: FX.size.thumb,
				left: checked ? FX.size.toggleW - FX.size.thumb - 3 : 3,
				background: "#F7F5FA",
				boxShadow: "0 1px 2px rgba(0,0,0,0.4)",
			}}
		/>
	</button>
);

// ─── Parameter row — SAME layout system as Effect Controls PropertyRow ───────
//
// Geometry contract (matches the Opacity/Volume rows exactly):
//   [ParamStopwatch 18px] [label — fixed 88px] [slider flex-1] [Input w-12]
//   [unit 26px] [reset — hover-reveal]
// The slider is the SHARED Radix component (`@/components/ui/slider`) with
// `h-0.5` — the identical physical slider Opacity/Volume render. Audio rows
// only supply parameter metadata; this component owns the layout.

export const FxParamRow: React.FC<{
	label: string;
	children: React.ReactNode;
	keyframe?: React.ReactNode;
	disabled?: boolean;
}> = ({ label, children, keyframe, disabled }) => (
	<div
		className={cn(
			"flex items-center gap-1.5 px-1 py-1 rounded-md group/row transition-colors hover:bg-[rgba(255,255,255,0.025)]",
			disabled && "opacity-45",
		)}
		style={{ minHeight: FX.size.paramRowH }}
	>
		<span className="w-[18px] flex-none flex items-center justify-center">
			{keyframe}
		</span>
		<span
			className="flex-none truncate text-[10px] font-light tracking-wide text-muted-foreground/70"
			style={{ width: FX.size.labelMinW }}
			title={label}
		>
			{label}
		</span>
		{children}
	</div>
);

/** Slider + value + unit + reset — the canonical range content, pixel-matched
 *  to the Opacity/Volume PropertyRow: shared Radix slider (flex-1), fixed
 *  centered numeric input, unit OUTSIDE the box, hover-reveal reset. */
export const FxSliderValue: React.FC<{
	value: number;
	min: number;
	max: number;
	step: number;
	unit?: string;
	disabled?: boolean;
	resetValue?: number;
	onChange: (v: number) => void;
	/** Opens an undo/gesture batch — pointer-down on the slider. */
	onGestureBegin?: () => void;
	/** Closes the batch — pointer commit on the slider; blur of the input. */
	onGestureEnd?: () => void;
}> = ({ value, min, max, step, unit, disabled, resetValue, onChange, onGestureBegin, onGestureEnd }) => (
	<>
		<div className="flex-1 min-w-0">
			<Slider
				value={[value]}
				min={min}
				max={max}
				step={step}
				disabled={disabled}
				onValueChange={([v]) => !disabled && onChange(v)}
				onPointerDown={() => onGestureBegin?.()}
				onValueCommit={() => onGestureEnd?.()}
				className="h-0.5"
			/>
		</div>

		<Input
			type="number"
			value={Math.round(value * 100) / 100}
			min={min}
			max={max}
			step={step}
			disabled={disabled}
			onFocus={() => onGestureBegin?.()}
			onBlur={() => onGestureEnd?.()}
			onChange={(e) => {
				const v = Number.parseFloat(e.target.value);
				if (!Number.isNaN(v)) onChange(v);
			}}
			className="w-14 h-6 px-1.5 text-[11px] text-center bg-[#202027] border border-[#34343E] rounded-md shrink-0 focus:outline-none focus:border-[rgba(167,139,250,0.55)]"
		/>

		{/* Unit lives OUTSIDE the value box so every box is identical */}
		<span
			className="flex-none text-[9px] text-muted-foreground overflow-hidden whitespace-nowrap"
			style={{ width: 26 }}
		>
			{unit ?? ""}
		</span>

		<button
			type="button"
			title="Reset to default"
			disabled={disabled || resetValue === undefined}
			onClick={(e) => {
				e.stopPropagation();
				if (!disabled && resetValue !== undefined) onChange(resetValue);
			}}
			className="opacity-0 group-hover/row:opacity-100 transition-opacity text-muted-foreground hover:text-white shrink-0"
		>
			<RotateCcw className="w-2 h-2" />
		</button>
	</>
);

// ─── Segmented control (Mono / Stereo — 24px) ────────────────────────────────

export const SegmentedControl: React.FC<{
	options: { label: string; value: string }[];
	value: string;
	onChange: (v: string) => void;
	disabled?: boolean;
}> = ({ options, value, onChange, disabled }) => (
	<div
		className="flex rounded-[5px] overflow-hidden"
		style={{ height: 24, border: `1px solid ${FX.border.secondary}` }}
	>
		{options.map((opt) => {
			const active = opt.value === value;
			return (
				<button
					key={opt.value}
					type="button"
					disabled={disabled}
					onClick={() => !disabled && onChange(opt.value)}
					className="flex-1 text-[10px] font-medium transition-colors disabled:opacity-40"
					style={{
						background: active ? FX.accent.softBgHover : "transparent",
						color: active ? FX.accent.bright : FX.text.meta,
						boxShadow: active
							? `inset 0 0 0 1px ${FX.accent.softBorder}`
							: "none",
					}}
				>
					{opt.label}
				</button>
			);
		})}
	</div>
);

// ─── Preset field (28px select + clear) ──────────────────────────────────────

export const PresetField: React.FC<{
	presets: { id: string; name: string }[];
	appliedId: string;
	appliedName?: string;
	disabled?: boolean;
	onApply: (id: string) => void;
	onClear: () => void;
}> = ({ presets, appliedId, appliedName, disabled, onApply, onClear }) => (
	<div
		className="group/preset flex items-center rounded-[5px] px-0.5 hover:bg-white/[0.025]"
		style={{ height: 28 }}
	>
		<span
			className="flex-none text-[11px] pr-2"
			style={{ minWidth: FX.size.labelMinW, color: FX.text.label }}
		>
			Preset
		</span>
		<select
			value={appliedId}
			disabled={disabled}
			title={
				appliedName ? `Applied: ${appliedName}` : "Choose a starting point"
			}
			onChange={(e) => {
				const p = presets.find((x) => x.id === e.target.value);
				if (p) onApply(p.id);
			}}
			className="flex-1 min-w-0 text-[11px] rounded-[5px] px-1.5 outline-none cursor-pointer disabled:opacity-40"
			style={{
				height: 24,
				background: FX.surface.input,
				border: `1px solid ${FX.border.field}`,
				color: FX.text.value,
			}}
		>
			<option value="">Default</option>
			{presets.map((p) => (
				<option key={p.id} value={p.id}>
					{p.name}
				</option>
			))}
		</select>
		{appliedId ? (
			<button
				type="button"
				title="Clear applied preset (keeps current values)"
				onClick={onClear}
				className="flex-none w-5 h-5 ml-0.5 flex items-center justify-center rounded text-[11px] opacity-0 group-hover/preset:opacity-100 transition-opacity"
				style={{ color: FX.text.meta }}
			>
				×
			</button>
		) : null}
	</div>
);

// ─── Advanced disclosure (28px, one separator) ───────────────────────────────

export const AdvancedRow: React.FC<{
	label: string;
	open: boolean;
	onToggle: () => void;
	children: React.ReactNode;
}> = ({ label, open, onToggle, children }) => (
	<div style={{ borderTop: `1px solid ${FX.border.secondary}`, marginTop: 2 }}>
		<button
			type="button"
			onClick={onToggle}
			className="w-full flex items-center gap-1 select-none hover:text-white/80 transition-colors"
			style={{ height: FX.size.advancedH, fontSize: 11, color: "#8C8993" }}
		>
			{open ? (
				<ChevronDown className="w-2.5 h-2.5" />
			) : (
				<ChevronRight className="w-2.5 h-2.5" />
			)}
			<span>{label}</span>
		</button>
		{open && <div className="space-y-[3px]">{children}</div>}
	</div>
);

// ─── Subgroup label (used sparingly) ─────────────────────────────────────────

export const GroupLabel: React.FC<{ children: React.ReactNode }> = ({
	children,
}) => (
	<div
		className="uppercase select-none"
		style={{
			fontSize: 10,
			letterSpacing: "0.08em",
			color: FX.text.group,
			paddingTop: 4,
			paddingBottom: 2,
		}}
	>
		{children}
	</div>
);

// ─── Header more-menu (Copy / Remove) ────────────────────────────────────────

export const FxMoreMenu: React.FC<{
	onCopy?: () => void;
	onRemove?: () => void;
}> = ({ onCopy, onRemove }) => {
	const [open, setOpen] = useState(false);
	const ref = useRef<HTMLDivElement>(null);

	useEffect(() => {
		if (!open) return;
		const onDown = (e: MouseEvent) => {
			if (!ref.current?.contains(e.target as Node)) setOpen(false);
		};
		document.addEventListener("mousedown", onDown);
		return () => document.removeEventListener("mousedown", onDown);
	}, [open]);

	return (
		<div ref={ref} className="relative flex-none">
			<button
				type="button"
				title="Effect actions"
				onClick={(e) => {
					e.stopPropagation();
					setOpen((o) => !o);
				}}
				className="w-5 h-5 flex items-center justify-center rounded transition-colors text-white/30 hover:text-white/70 hover:bg-white/[0.06]"
			>
				<MoreVertical className="w-3.5 h-3.5" />
			</button>
			{open && (
				<div
					className="absolute right-0 top-full mt-1 z-50 min-w-[120px] rounded-[6px] py-1 overflow-hidden"
					style={{
						background: FX.surface.cardElevated,
						border: `1px solid ${FX.border.card}`,
						boxShadow: "0 6px 20px rgba(0,0,0,0.55)",
					}}
				>
					{onCopy && (
						<button
							type="button"
							onClick={(e) => {
								e.stopPropagation();
								onCopy();
								setOpen(false);
							}}
							className="w-full text-left px-2.5 py-1.5 text-[11px] hover:bg-white/[0.05]"
							style={{ color: FX.text.label }}
						>
							Copy Effect
						</button>
					)}
					{onRemove && (
						<button
							type="button"
							onClick={(e) => {
								e.stopPropagation();
								onRemove();
								setOpen(false);
							}}
							className="w-full text-left px-2.5 py-1.5 text-[11px] hover:bg-white/[0.05]"
							style={{ color: FX.signal.warning }}
						>
							Remove Effect
						</button>
					)}
				</div>
			)}
		</div>
	);
};

// ─── Effect header (38px — identical geometry for every effect) ──────────────

export const EffectHeader: React.FC<{
	name: string;
	muted: boolean;
	collapsed: boolean;
	onToggleCollapsed: () => void;
	onToggleMuted: () => void;
	onReset: () => void;
	onCopy?: () => void;
	onRemove?: () => void;
}> = ({
	name,
	muted,
	collapsed,
	onToggleCollapsed,
	onToggleMuted,
	onReset,
	onCopy,
	onRemove,
}) => (
	<div
		className="flex items-center gap-2 flex-none"
		style={{ height: FX.size.headerH, padding: "0 2px" }}
	>
		<button
			type="button"
			onClick={onToggleCollapsed}
			title={collapsed ? "Expand effect" : "Collapse effect"}
			className="w-4 h-4 flex-none flex items-center justify-center rounded text-white/40 hover:text-white/80 hover:bg-white/[0.06] transition-colors"
		>
			{collapsed ? (
				<ChevronRight className="w-3 h-3" />
			) : (
				<ChevronDown className="w-3 h-3" />
			)}
		</button>
		<FxBadge muted={muted} />
		<span
			className="flex-1 min-w-0 truncate"
			style={{
				fontSize: 13,
				fontWeight: 500,
				color: muted ? FX.text.disabled : FX.text.primary,
			}}
			title={name}
		>
			{name}
		</span>
		<span
			className="flex-none text-[10px] select-none"
			style={{ color: muted ? FX.text.disabled : FX.signal.neutral }}
		>
			Bypass
		</span>
		<FxToggle
			checked={muted}
			onChange={onToggleMuted}
			title={muted ? "Enable effect" : "Bypass effect"}
		/>
		<button
			type="button"
			onClick={onReset}
			title="Reset all parameters"
			className="w-5 h-5 flex-none flex items-center justify-center rounded text-white/30 hover:text-white/80 hover:bg-white/[0.06] transition-colors"
		>
			<svg
				width="12"
				height="12"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				strokeWidth="2"
				strokeLinecap="round"
				strokeLinejoin="round"
			>
				<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
				<path d="M3 3v5h5" />
			</svg>
		</button>
		<FxMoreMenu onCopy={onCopy} onRemove={onRemove} />
	</div>
);
