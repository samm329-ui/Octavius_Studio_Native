"use client";

import ColorPicker from "@/components/color-picker";
import { Input } from "@/components/ui/input";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import { Slider } from "@/components/ui/slider";
import { NumericField } from "@/components/ui/numeric-field";
import PanelSwitch from "./panel-switch";
import { ChevronDown, ChevronRight, X } from "lucide-react";
import React, { useState } from "react";

interface AppearanceSectionProps {
	clipId: string;
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
	onOpacityChange: (value: number) => void;
}

const ColorRow = ({
	label,
	value,
	open,
	onOpenChange,
	onChange,
	title,
}: {
	label: string;
	value: string;
	open: boolean;
	onOpenChange: (v: boolean) => void;
	onChange: (v: string) => void;
	title: string;
}) => {
	const [pendingValue, setPendingValue] = useState(value);

	const handleOpen = (isOpen: boolean) => {
		if (isOpen) setPendingValue(value);
		onOpenChange(isOpen);
	};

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
										value === "transparent"
											? "repeating-conic-gradient(#808080 0% 25%, transparent 0% 50%) 50% / 8px 8px"
											: value,
								}}
								className="absolute left-0.5 top-0.5 h-5 w-5 flex-none cursor-pointer rounded border border-border"
							/>
							<Input
								className="pointer-events-none h-6 pl-8 text-[10px]"
								value={value}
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
								onClick={() => onOpenChange(false)}
							/>
						</div>
						<ColorPicker
							value={pendingValue === "transparent" ? "#000000" : pendingValue}
							format="hex"
							solid
							onChange={(v: string) => setPendingValue(v)}
							debounce={false}
						/>
						<div className="flex justify-end gap-2 mt-3 pt-2 border-t border-border/30">
							<button
								type="button"
								onClick={() => { setPendingValue(value); onOpenChange(false); }}
								className="px-3 py-1 text-[10px] rounded bg-zinc-800 text-zinc-300 hover:bg-zinc-700 transition-colors"
							>
								Cancel
							</button>
							<button
								type="button"
								onClick={() => { onChange(pendingValue); onOpenChange(false); }}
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

export const AppearanceSection: React.FC<AppearanceSectionProps> = ({
	details,
	onPropertyChange,
	onOpacityChange,
}) => {
	const [isOpen, setIsOpen] = useState(false);
	const [fillColorOpen, setFillColorOpen] = useState(false);
	const [gradientColorAOpen, setGradientColorAOpen] = useState(false);
	const [gradientColorBOpen, setGradientColorBOpen] = useState(false);
	const [bgColorOpen, setBgColorOpen] = useState(false);
	const [strokeColorOpen, setStrokeColorOpen] = useState(false);
	const [shadowColorOpen, setShadowColorOpen] = useState(false);
	const [glowColorOpen, setGlowColorOpen] = useState(false);

	const color = details.color || "#ffffff";
	const backgroundColor = details.backgroundColor || "transparent";
	const borderColor = details.borderColor || "#000000";
	const borderWidth = details.borderWidth || 0;
	const borderRadius = details.borderRadius || 0;
	const boxShadow = details.boxShadow || {
		color: "#000000",
		x: 0,
		y: 0,
		blur: 0,
	};
	const opacity =
		details.opacity !== undefined ? Math.round(details.opacity * 100) : 100;
	const gradient = details.textGradient || {
		enabled: false,
		type: "linear",
		colorA: color,
		colorB: "#c4b5fd",
		angle: 90,
	};
	const innerShadow = details.innerShadow || {
		enabled: false,
		color: "#000000",
		x: 0,
		y: 2,
		blur: 8,
		opacity: 40,
	};
	const glow = details.glow || {
		enabled: false,
		color: "#c4b5fd",
		blur: 18,
		opacity: 70,
	};
	const shadowEnabled = Boolean(
		details.shadowEnabled ?? (boxShadow.x || boxShadow.y || boxShadow.blur),
	);
	const strokeEnabled = Boolean(details.strokeEnabled ?? borderWidth > 0);
	const backgroundEnabled = backgroundColor !== "transparent";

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
				<span className="truncate">Styling</span>
			</button>
		{isOpen && (
			<div className="pb-1 px-1.5">
					<ColorRow
						label="Fill"
						value={color}
						open={fillColorOpen}
						onOpenChange={setFillColorOpen}
						onChange={(v) => {
							if (typeof v === "string" && v.includes("gradient")) {
								onPropertyChange("textGradient", {
									...gradient,
									enabled: true,
									gradient: v,
								});
							} else {
								onPropertyChange("color", v);
							}
						}}
						title="Fill"
					/>

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Gradient
						</span>
						<div className="flex flex-1 items-center justify-between gap-2 min-w-0">
							<span className="text-[10px] text-zinc-200 truncate">
								{gradient.enabled ? gradient.type : "Off"}
							</span>
							<PanelSwitch
								checked={Boolean(gradient.enabled)}
								onCheckedChange={(checked) =>
									onPropertyChange("textGradient", {
										...gradient,
										enabled: checked,
									})
								}
							/>
						</div>
					</div>

					{gradient.enabled && (
						<>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Type
								</span>
								<div className="flex-1 flex items-center gap-1">
									<button
										onClick={() =>
											onPropertyChange("textGradient", {
												...gradient,
												type: "linear",
											})
										}
										className={`flex-1 px-2 py-0.5 text-[9px] rounded border transition-colors ${
											gradient.type === "linear"
												? "bg-emerald-500/20 border-emerald-500/30 text-emerald-400"
												: "bg-white/5 border-white/10 text-zinc-500 hover:bg-white/10"
										}`}
									>
										Linear
									</button>
									<button
										onClick={() =>
											onPropertyChange("textGradient", {
												...gradient,
												type: "radial",
											})
										}
										className={`flex-1 px-2 py-0.5 text-[9px] rounded border transition-colors ${
											gradient.type === "radial"
												? "bg-emerald-500/20 border-emerald-500/30 text-emerald-400"
												: "bg-white/5 border-white/10 text-zinc-500 hover:bg-white/10"
										}`}
									>
										Radial
									</button>
								</div>
							</div>
							<ColorRow
								label="Color A"
								value={gradient.colorA}
								open={gradientColorAOpen}
								onOpenChange={setGradientColorAOpen}
								onChange={(v) =>
									onPropertyChange("textGradient", { ...gradient, colorA: v })
								}
								title="Gradient Color A"
							/>
							<ColorRow
								label="Color B"
								value={gradient.colorB}
								open={gradientColorBOpen}
								onOpenChange={setGradientColorBOpen}
								onChange={(v) =>
									onPropertyChange("textGradient", { ...gradient, colorB: v })
								}
								title="Gradient Color B"
							/>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Angle
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<Slider
										value={[gradient.angle]}
										min={0}
										max={360}
										step={1}
										onValueChange={([v]) =>
											onPropertyChange("textGradient", {
												...gradient,
												angle: v,
											})
										}
									/>
									<NumericField
										className="w-[52px] flex-none justify-end"
										value={Number(gradient.angle) || 90}
										onChange={(v) => onPropertyChange("textGradient", { ...gradient, angle: v })}
										min={0}
										max={360}
										step={1}
										unit="°"
										ariaLabel="Gradient angle"
									/>
								</div>
							</div>
						</>
					)}

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Stroke
						</span>
						<div className="flex flex-1 items-center justify-between gap-2 min-w-0">
							<span className="text-[10px] text-zinc-200 truncate">
								{strokeEnabled ? `${borderWidth}px` : "Off"}
							</span>
							<PanelSwitch
								checked={strokeEnabled}
								onCheckedChange={(checked) => {
									onPropertyChange("strokeEnabled", checked);
									onPropertyChange(
										"borderWidth",
										checked ? Math.max(2, borderWidth) : 0,
									);
								}}
							/>
						</div>
					</div>

					{strokeEnabled && (
						<>
							<ColorRow
								label="Stroke"
								value={borderColor}
								open={strokeColorOpen}
								onOpenChange={setStrokeColorOpen}
								onChange={(v) => onPropertyChange("borderColor", v)}
								title="Stroke"
							/>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Width
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<Slider
										value={[borderWidth]}
										min={0}
										max={48}
										step={1}
										onValueChange={([v]) => onPropertyChange("borderWidth", v)}
									/>
									<NumericField
										className="w-[52px] flex-none justify-end"
										value={Number(borderWidth) || 0}
										onChange={(v) => onPropertyChange("borderWidth", v)}
										min={0}
										max={48}
										step={1}
										ariaLabel="Border width"
									/>
								</div>
							</div>
						</>
					)}

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Shadow
						</span>
						<div className="flex flex-1 items-center justify-between gap-2 min-w-0">
							<span className="text-[10px] text-zinc-200 truncate">
								{shadowEnabled ? "On" : "Off"}
							</span>
							<PanelSwitch
								checked={shadowEnabled}
								onCheckedChange={(checked) => {
									onPropertyChange("shadowEnabled", checked);
									onPropertyChange(
										"boxShadow",
										checked
											? {
													...boxShadow,
													y: boxShadow.y || 8,
													blur: boxShadow.blur || 16,
												}
											: { ...boxShadow, x: 0, y: 0, blur: 0 },
									);
								}}
							/>
						</div>
					</div>

					{shadowEnabled && (
						<>
							<ColorRow
								label="Shadow"
								value={boxShadow.color}
								open={shadowColorOpen}
								onOpenChange={setShadowColorOpen}
								onChange={(v) =>
									onPropertyChange("boxShadow", { ...boxShadow, color: v })
								}
								title="Shadow"
							/>
							{(["x", "y", "blur"] as const).map((key) => (
								<div
									key={key}
									className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group"
								>
									<span className="text-[10px] text-muted-foreground w-12 flex-none truncate capitalize">
										{key}
									</span>
									<div className="flex-1 min-w-0 flex items-center gap-2">
										<Slider
											value={[boxShadow[key] || 0]}
											min={key === "blur" ? 0 : -60}
											max={key === "blur" ? 120 : 60}
											step={1}
											onValueChange={([v]) =>
												onPropertyChange("boxShadow", {
													...boxShadow,
													[key]: v,
												})
											}
										/>
										<NumericField
											className="w-[52px] flex-none justify-end"
											value={Number(boxShadow[key]) || 0}
											onChange={(v) => onPropertyChange("boxShadow", { ...boxShadow, [key]: v })}
											ariaLabel={`Shadow ${key}`}
										/>
									</div>
								</div>
							))}
						</>
					)}

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Inner
						</span>
						<div className="flex flex-1 items-center justify-between gap-2 min-w-0">
							<span className="text-[10px] text-zinc-200 truncate">
								{innerShadow.enabled ? "On" : "Off"}
							</span>
							<PanelSwitch
								checked={Boolean(innerShadow.enabled)}
								onCheckedChange={(checked) =>
									onPropertyChange("innerShadow", {
										...innerShadow,
										enabled: checked,
									})
								}
							/>
						</div>
					</div>

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Glow
						</span>
						<div className="flex flex-1 items-center justify-between gap-2 min-w-0">
							<span className="text-[10px] text-zinc-200 truncate">
								{glow.enabled ? `${glow.blur}px` : "Off"}
							</span>
							<PanelSwitch
								checked={Boolean(glow.enabled)}
								onCheckedChange={(checked) =>
									onPropertyChange("glow", { ...glow, enabled: checked })
								}
							/>
						</div>
					</div>

					{glow.enabled && (
						<>
							<ColorRow
								label="Glow"
								value={glow.color}
								open={glowColorOpen}
								onOpenChange={setGlowColorOpen}
								onChange={(v) =>
									onPropertyChange("glow", { ...glow, color: v })
								}
								title="Glow Color"
							/>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Blur
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<Slider
										value={[glow.blur]}
										min={0}
										max={50}
										step={1}
										onValueChange={([v]) =>
											onPropertyChange("glow", { ...glow, blur: v })
										}
									/>
									<NumericField
										className="w-[52px] flex-none justify-end"
										value={Number(glow.blur) || 0}
										onChange={(v) => onPropertyChange("glow", { ...glow, blur: v })}
										min={0}
										max={100}
										step={1}
										ariaLabel="Glow blur"
									/>
								</div>
							</div>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Alpha
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<Slider
										value={[glow.opacity]}
										min={0}
										max={100}
										step={1}
										onValueChange={([v]) =>
											onPropertyChange("glow", { ...glow, opacity: v })
										}
									/>
									<NumericField
										className="w-[52px] flex-none justify-end"
										value={Number(glow.opacity) || 0}
										onChange={(v) => onPropertyChange("glow", { ...glow, opacity: v })}
										min={0}
										max={1}
										step={0.01}
										precision={2}
										ariaLabel="Glow opacity"
									/>
								</div>
							</div>
						</>
					)}

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							BG
						</span>
						<div className="flex flex-1 items-center justify-between gap-2 min-w-0">
							<span className="text-[10px] text-zinc-200 truncate">
								{backgroundEnabled ? backgroundColor : "Off"}
							</span>
							<PanelSwitch
								checked={backgroundEnabled}
								onCheckedChange={(checked) =>
									onPropertyChange(
										"backgroundColor",
										checked ? "#000000" : "transparent",
									)
								}
							/>
						</div>
					</div>

					{backgroundEnabled && (
						<>
							<ColorRow
								label="BG"
								value={backgroundColor}
								open={bgColorOpen}
								onOpenChange={setBgColorOpen}
								onChange={(v) => onPropertyChange("backgroundColor", v)}
								title="Background"
							/>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Curve
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<Slider
										value={[borderRadius]}
										min={0}
										max={100}
										step={1}
										onValueChange={([v]) => onPropertyChange("borderRadius", v)}
									/>
									<NumericField
										className="w-[52px] flex-none justify-end"
										value={Number(borderRadius) || 0}
										onChange={(v) => onPropertyChange("borderRadius", v)}
										min={0}
										max={100}
										step={1}
										unit="px"
										ariaLabel="Border radius"
									/>
								</div>
							</div>
						</>
					)}

					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Opacity
						</span>
						<div className="flex-1 min-w-0 flex items-center gap-2">
							<Slider
								value={[opacity]}
								min={0}
								max={100}
								step={1}
								onValueChange={([v]) => onOpacityChange(v)}
							/>
								<NumericField
									className="w-[52px] flex-none justify-end"
									value={Number(opacity) || 0}
									onChange={(v) => onOpacityChange(v)}
									min={0}
									max={100}
									step={1}
									unit="%"
									ariaLabel="Fill opacity"
								/>
						</div>
					</div>
				</div>
			)}
		</div>
	);
};
