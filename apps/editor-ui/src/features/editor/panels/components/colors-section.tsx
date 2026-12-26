"use client";

import { ColorChip, HexInput } from "@/components/ui/studio-color";
import { StudioSelect } from "@/components/ui/studio-select";
import { NumericField } from "@/components/ui/numeric-field";
import { Slider } from "@/components/ui/slider";
import PanelSwitch from "./panel-switch";
import { ChevronDown, ChevronRight } from "lucide-react";
import React, { useState } from "react";

interface ColorsSectionProps {
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
}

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

	const color = details.color || "#ffffff";
	const gradient = details.textGradient || {
		enabled: false,
		type: "linear",
		colorA: color,
		colorB: "#B7A9E8",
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
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[11px] text-muted-foreground w-12 flex-none truncate">
							Fill
						</span>
						<ColorChip
							value={color}
							onChange={(v) => onPropertyChange("color", v)}
							title="Fill color"
						/>
						<HexInput
							value={color}
							onChange={(v) => onPropertyChange("color", v)}
							ariaLabel="Fill color hex"
						/>
					</div>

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
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[11px] text-muted-foreground w-12 flex-none truncate">
									Color A
								</span>
								<ColorChip
									value={gradient.colorA || color}
									onChange={(v) =>
										onPropertyChange("textGradient", { ...gradient, colorA: v })
									}
									title="Gradient start color"
								/>
								<HexInput
									value={gradient.colorA || color}
									onChange={(v) =>
										onPropertyChange("textGradient", { ...gradient, colorA: v })
									}
									ariaLabel="Gradient start color hex"
								/>
							</div>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[11px] text-muted-foreground w-12 flex-none truncate">
									Color B
								</span>
								<ColorChip
									value={gradient.colorB || "#B7A9E8"}
									onChange={(v) =>
										onPropertyChange("textGradient", { ...gradient, colorB: v })
									}
									title="Gradient end color"
								/>
								<HexInput
									value={gradient.colorB || "#B7A9E8"}
									onChange={(v) =>
										onPropertyChange("textGradient", { ...gradient, colorB: v })
									}
									ariaLabel="Gradient end color hex"
								/>
							</div>
							<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
									Type
								</span>
								<div className="flex-1 min-w-0 flex items-center gap-2">
									<StudioSelect
										ariaLabel="Text gradient type"
										value={gradient.type || "linear"}
										options={[
											{ value: "linear", label: "Linear" },
											{ value: "radial", label: "Radial" },
										]}
										onChange={(type) =>
											onPropertyChange("textGradient", {
												...gradient,
												type,
											})
										}
									/>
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
