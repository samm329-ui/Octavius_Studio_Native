"use client";

import ColorPicker from "@/components/color-picker";
import { Input } from "@/components/ui/input";
import { NumericField } from "@/components/ui/numeric-field";
import { Slider } from "@/components/ui/slider";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import PanelSwitch from "./panel-switch";
import { ChevronDown, ChevronRight, X } from "lucide-react";
import React, { useState, useCallback } from "react";

interface ColorsSectionProps {
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
}

interface ColorRowProps {
	label: string;
	value: string;
	open: boolean;
	onOpenChange: (v: boolean) => void;
	onChange: (v: string) => void;
	title: string;
}

const ColorRow: React.FC<ColorRowProps> = ({
	label,
	value,
	open,
	onOpenChange,
	onChange,
	title,
}) => {
	const [pendingValue, setPendingValue] = useState(value);

	const handleOpen = useCallback(
		(isOpen: boolean) => {
			if (isOpen) {
				setPendingValue(value);
			}
			onOpenChange(isOpen);
		},
		[value, onOpenChange],
	);

	const handleOk = useCallback(() => {
		onChange(pendingValue);
		onOpenChange(false);
	}, [pendingValue, onChange, onOpenChange]);

	const handleCancel = useCallback(() => {
		setPendingValue(value);
		onOpenChange(false);
	}, [value, onOpenChange]);

	return (
		<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
			<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
				{label}
			</span>
			<div className="flex-1 min-w-0">
				<Popover open={open} onOpenChange={handleOpen}>
					<PopoverTrigger asChild>
						<div className="relative">
							<div
								style={{
									background:
										value === "transparent" || !value
											? "repeating-conic-gradient(#808080 0% 25%, transparent 0% 50%) 50% / 8px 8px"
											: value,
								}}
								className="absolute left-0.5 top-0.5 h-5 w-5 flex-none cursor-pointer rounded border border-border"
							/>
							<Input
								className="pointer-events-none h-6 pl-8 text-[10px]"
								value={value || "transparent"}
								onChange={() => {}}
							/>
						</div>
					</PopoverTrigger>
					<PopoverContent
						className="z-[300] w-[280px] p-4"
						side="bottom"
						align="end"
					>
						<div className="flex w-[266px] cursor-grab justify-between rounded-t-lg bg-popover px-4 pt-4">
							<p className="text-sm font-bold">{title}</p>
							<X
								className="h-4 w-4 cursor-pointer text-muted-foreground"
								onClick={handleCancel}
							/>
						</div>
						<ColorPicker
							value={pendingValue && pendingValue !== "transparent" ? pendingValue : "#000000"}
							format="hex"
							solid
							onChange={(v: string) => setPendingValue(v)}
							debounce={false}
						/>
						<div className="flex justify-end gap-2 mt-3 pt-2 border-t border-border/30">
							<button
								type="button"
								onClick={handleCancel}
								className="px-3 py-1 text-[10px] rounded bg-zinc-800 text-zinc-300 hover:bg-zinc-700 transition-colors"
							>
								Cancel
							</button>
							<button
								type="button"
								onClick={handleOk}
								className="px-3 py-1 text-[10px] rounded bg-blue-600 text-white hover:bg-blue-500 transition-colors"
							>
								OK
							</button>
						</div>
					</PopoverContent>
				</Popover>
			</div>
		</div>
	);
};

/**
 * Colors section.
 *
 * Owns the per-selection text color and gradient fill. Background
 * colors live in the Background section. The Fill popover supports
 * solid color only (gradient has its own toggle below).
 */
export const ColorsSection: React.FC<ColorsSectionProps> = ({
	details,
	onPropertyChange,
}) => {
	const [isOpen, setIsOpen] = useState(true);
	const [fillColorOpen, setFillColorOpen] = useState(false);
	const [gradientAOpen, setGradientAOpen] = useState(false);
	const [gradientBOpen, setGradientBOpen] = useState(false);

	const color = details.color || "#ffffff";
	const gradient = details.textGradient || {
		enabled: false,
		type: "linear",
		colorA: color,
		colorB: "#c4b5fd",
		angle: 90,
	};

	return (
		<div className="border-b border-border/30">
			<button
				type="button"
				onClick={() => setIsOpen(!isOpen)}
				className="flex items-center gap-1 w-full px-1.5 py-1 text-[10px] font-medium text-muted-foreground hover:text-white transition-colors cursor-pointer"
			>
				{isOpen ? (
					<ChevronDown className="w-2 h-2 shrink-0" />
				) : (
					<ChevronRight className="w-2 h-2 shrink-0" />
				)}
				<span className="truncate">Colors</span>
			</button>
			{isOpen && (
				<div className="pb-1 px-1.5">
					<ColorRow
						label="Fill"
						value={color}
						open={fillColorOpen}
						onOpenChange={setFillColorOpen}
						onChange={(v) => {
							onPropertyChange("color", v);
						}}
						title="Fill"
					/>

					{/* Gradient sub-block */}
					<div className="mt-1.5 mb-0.5 flex items-center justify-between px-1.5 py-0.5">
						<span className="text-[10px] text-muted-foreground">Gradient</span>
						<PanelSwitch
							checked={Boolean(gradient.enabled)}
							onCheckedChange={(v) =>
								onPropertyChange("textGradient", { ...gradient, enabled: v })
							}
						/>
					</div>
					{gradient.enabled && (
						<>
							<ColorRow
								label="Color A"
								value={gradient.colorA || color}
								open={gradientAOpen}
								onOpenChange={setGradientAOpen}
								onChange={(v) =>
									onPropertyChange("textGradient", { ...gradient, colorA: v })
								}
								title="Gradient A"
							/>
							<ColorRow
								label="Color B"
								value={gradient.colorB || "#c4b5fd"}
								open={gradientBOpen}
								onOpenChange={setGradientBOpen}
								onChange={(v) =>
									onPropertyChange("textGradient", { ...gradient, colorB: v })
								}
								title="Gradient B"
							/>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Type
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<select
										value={gradient.type || "linear"}
										onChange={(e) =>
											onPropertyChange("textGradient", {
												...gradient,
												type: e.target.value,
											})
										}
										className="h-6 w-full text-[10px] bg-zinc-900 border border-border/40 rounded px-1"
									>
										<option value="linear">Linear</option>
										<option value="radial">Radial</option>
									</select>
								</div>
							</div>
							{gradient.type === "linear" && (
								<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
									<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
										Angle
									</span>
									<div className="flex-1 min-w-0 flex items-center gap-2">
								<Slider
									min={0}
									max={360}
									step={1}
									value={[gradient.angle ?? 90]}
									onValueChange={([v]) =>
										onPropertyChange("textGradient", {
											...gradient,
											angle: v,
										})
									}
									className="flex-1 h-0.5"
								/>
								<NumericField
									className="w-[46px] flex-none justify-end"
									value={Number(gradient.angle) || 90}
									onChange={(v) =>
										onPropertyChange("textGradient", {
											...gradient,
											angle: v,
										})
									}
									min={0}
									max={360}
									step={1}
									unit="°"
									ariaLabel="Gradient angle"
								/>
								</div>
								</div>
							)}
						</>
					)}
				</div>
			)}
		</div>
	);
};

export default ColorsSection;
