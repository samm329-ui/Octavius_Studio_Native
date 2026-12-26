// Part 2 of the split module (mechanical; logic unchanged).
import type { BackgroundSectionProps, BackgroundShadow, FillType } from "./part_01";
import { ColorChip, HexInput } from "./part_01";
import { StudioSelect } from "@/components/ui/studio-select";
import {
	TEXT_BOX_FILL_MODES,
	TEXT_GLASS_CAPABILITY_NOTE,
} from "../../text-effect-capabilities";
import PanelSwitch from "../panel-switch";
import {
	Link2,
	Unlink,
	X,
} from "lucide-react";
import React, { useState, useEffect, useRef } from "react";
import { SliderInputRow } from "../slider-input-row";
import { SectionShell } from "@/components/ui/section-renderer";
import { resolveCanonicalBoxPadding } from "../../../render/shared/caption-box-style";


/**
 * Background section.
 *
 * Renders the box background (when enabled) with the new full
 * controls: Fill Type dropdown, Fill Color, Opacity, Padding X/Y,
 * Width/Height, Corner Radius (link/unlink), Background Blur,
 * Background Shadow (toggle + color / opacity / X / Y / blur).
 *
 * The data shape matches the renderer's expectations:
 *   boxBackgroundEnabled, boxStyle, boxColor, boxOpacity,
 *   boxPaddingX, boxPaddingY, boxRadius, boxRadiusTL/TR/BL/BR,
 *   boxRadiusLinked, boxBlur, boxBorderWidth, boxBorderColor,
 *   boxShadow2.
 */
export const BackgroundSection: React.FC<BackgroundSectionProps> = ({
	details,
	onPropertyChange,
	wordMode = false,
}) => {
	const [linkRadius, setLinkRadius] = useState<boolean>(
		details.boxRadiusLinked !== false,
	);

	// Sync linkRadius with external changes (e.g., undo/redo)
	useEffect(() => {
		setLinkRadius(details.boxRadiusLinked !== false);
	}, [details.boxRadiusLinked]);

	const bgEnabled = Boolean(details.boxBackgroundEnabled);
	const fillType: FillType = (details.boxStyle as FillType) ?? "solid";
	const bgColor = (details.boxColor as string) ?? "#000000";
	const bgOpacity = (details.boxOpacity as number) ?? 0.8;
	// TXT-016 (D4): display resolves through the same canonical chain as
	// the renderers (in word mode `details` is the resolved overlay).
	const { padX: bgPadX, padY: bgPadY } = resolveCanonicalBoxPadding(details);
	const bgRadius = (details.boxRadius as number) ?? 8;
	const bgRadiusTL = (details.boxRadiusTL as number) ?? bgRadius;
	const bgRadiusTR = (details.boxRadiusTR as number) ?? bgRadius;
	const bgRadiusBL = (details.boxRadiusBL as number) ?? bgRadius;
	const bgRadiusBR = (details.boxRadiusBR as number) ?? bgRadius;
	const bgBorderWidth = (details.boxBorderWidth as number) ?? 0;
	const bgBorderColor = (details.boxBorderColor as string) ?? "#ffffff";
	const bgShadow: BackgroundShadow =
		(details.boxShadow2 as BackgroundShadow) ?? {
			enabled: false,
			color: "#000000",
			x: 0,
			y: 2,
			blur: 8,
			opacity: 0.5,
		};
	const bgGradientColorA = (details.boxGradientColorA as string) ?? "#ffffff";
	const bgGradientColorB = (details.boxGradientColorB as string) ?? "#B7A9E8";
	const bgGradientAngle = (details.boxGradientAngle as number) ?? 90;
	const bgGradientType = (details.boxGradientType as string) ?? "linear";

	return (
		<SectionShell
			title="Background"
			defaultOpen
			enabled={bgEnabled}
			bodyClassName="flex flex-col gap-0.5 pb-1"
			actions={
				<PanelSwitch
					checked={bgEnabled}
					onCheckedChange={(v) => {
						if (v) {
							// Establish a valid paintable state when re-enabling:
							// stale `boxColor: "transparent"` is truthy in JS but
							// paints nothing, leaving only the border visible.
							if (!details.boxColor || details.boxColor === "transparent") {
								onPropertyChange("boxColor", "#000000");
							}
							if (details.boxOpacity === undefined || details.boxOpacity === 0) {
								onPropertyChange("boxOpacity", 0.8);
							}
						}
						onPropertyChange("boxBackgroundEnabled", v);
					}}
				/>
			}
		>
					{/* Fill Type dropdown */}
					<div className="flex items-center gap-1 px-1.5 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[11px] text-muted-foreground w-12 flex-none truncate">
							Fill
						</span>
						<div className="flex-1 min-w-0">
							<StudioSelect
								ariaLabel="Background fill type"
								value={fillType}
								options={TEXT_BOX_FILL_MODES}
								onChange={(next) => {
									const v = next as FillType;
									onPropertyChange("boxStyle", v);
									if (v === "gradient") {
										// Stamp the gradient defaults on entry so
										// the export snapshot always carries
										// gradient colors once boxStyle is
										// "gradient". The native gate requires
										// colors to be present; the preview
										// already falls back to these values.
										onPropertyChange("boxGradientType", details.boxGradientType ?? "linear");
										onPropertyChange("boxGradientColorA", details.boxGradientColorA ?? "#ffffff");
										onPropertyChange("boxGradientColorB", details.boxGradientColorB ?? "#B7A9E8");
										onPropertyChange("boxGradientAngle", details.boxGradientAngle ?? 90);
									}
								}}
							/>
						</div>
					</div>

					{/* Color + Hex — solid mode */}
					{fillType === "solid" && (
						<div className="flex items-center gap-1.5 px-1.5 py-0.5">
							<span className="text-[11px] text-muted-foreground w-12 flex-none">
								Color
							</span>
							<ColorChip
								value={bgColor}
								onChange={(v) => onPropertyChange("boxColor", v)}
								title="Background color"
							/>
							<HexInput
								value={bgColor}
								onChange={(v) => onPropertyChange("boxColor", v)}
								ariaLabel="Background color hex"
							/>
						</div>
					)}

					{/* Gradient controls */}
					{fillType === "gradient" && (
						<>
							<div className="flex items-center gap-1 px-1.5 py-0.5 hover:bg-white/5 rounded group">
								<span className="text-[11px] text-muted-foreground w-12 flex-none truncate">
									Type
								</span>
								<div className="flex-1 min-w-0">
									<StudioSelect
										ariaLabel="Background gradient type"
										value={bgGradientType}
										options={[
											{ value: "linear", label: "Linear" },
											{ value: "radial", label: "Radial" },
										]}
										onChange={(v) => onPropertyChange("boxGradientType", v)}
									/>
								</div>
							</div>
							<div className="flex items-center gap-1.5 px-1.5 py-0.5">
								<span className="text-[11px] text-muted-foreground w-12 flex-none">
									Color A
								</span>
								<ColorChip
									value={bgGradientColorA}
									onChange={(v) => onPropertyChange("boxGradientColorA", v)}
									title="Gradient start color"
								/>
								<HexInput
									value={bgGradientColorA}
									onChange={(v) => onPropertyChange("boxGradientColorA", v)}
									ariaLabel="Gradient start color hex"
								/>
							</div>
							<div className="flex items-center gap-1.5 px-1.5 py-0.5">
								<span className="text-[11px] text-muted-foreground w-12 flex-none">
									Color B
								</span>
								<ColorChip
									value={bgGradientColorB}
									onChange={(v) => onPropertyChange("boxGradientColorB", v)}
									title="Gradient end color"
								/>
								<HexInput
									value={bgGradientColorB}
									onChange={(v) => onPropertyChange("boxGradientColorB", v)}
									ariaLabel="Gradient end color hex"
								/>
							</div>
							{bgGradientType === "linear" && (
								<SliderInputRow
									label="Angle"
									value={bgGradientAngle}
									min={0}
									max={360}
									step={1}
									unit="deg"
									defaultValue={90}
									onChange={(v) => onPropertyChange("boxGradientAngle", v)}
									onReset={() => onPropertyChange("boxGradientAngle", 90)}
								/>
							)}
						</>
					)}

					{/* Glass has no native backdrop-sampling path. Keep the serialized
						legacy value untouched, but do not offer a control that cannot
						change the rendered result. */}
					{fillType === "glass" && (
						<p
							role="note"
							className="mx-1.5 mt-1 rounded border border-white/10 bg-white/[0.03] px-2 py-1.5 text-[10px] leading-relaxed text-zinc-400"
						>
							{TEXT_GLASS_CAPABILITY_NOTE}
						</p>
					)}

					<SliderInputRow
						label="Opacity"
						value={Math.round(bgOpacity * 100)}
						min={0}
						max={100}
						step={1}
						unit="%"
						defaultValue={80}
						onChange={(v) => onPropertyChange("boxOpacity", v / 100)}
						onReset={() => onPropertyChange("boxOpacity", 0.8)}
					/>
					<SliderInputRow
						label="Pad X"
						value={bgPadX}
						min={0}
						max={120}
						step={1}
						unit="px"
						defaultValue={16}
						onChange={(v) => onPropertyChange("boxPaddingX", v)}
						onReset={() => onPropertyChange("boxPaddingX", 16)}
					/>
					<SliderInputRow
						label="Pad Y"
						value={bgPadY}
						min={0}
						max={120}
						step={1}
						unit="px"
						defaultValue={8}
						onChange={(v) => onPropertyChange("boxPaddingY", v)}
						onReset={() => onPropertyChange("boxPaddingY", 8)}
					/>

					{/* Curvature with link/unlink */}
					<div className="flex items-center justify-between px-1.5 py-0.5">
						<span className="text-[10px] text-muted-foreground">
							Corner Radius
						</span>
						<button
							type="button"
							onClick={() => {
								const next = !linkRadius;
								setLinkRadius(next);
								if (next) {
									const unified = bgRadiusTL || bgRadius;
									(onPropertyChange as any)({
										boxRadiusLinked: next,
										boxRadius: unified,
										boxRadiusTL: unified,
										boxRadiusTR: unified,
										boxRadiusBL: unified,
										boxRadiusBR: unified,
									});
								} else {
									onPropertyChange("boxRadiusLinked", next);
								}
							}}
							className={
								"h-5 w-5 flex items-center justify-center rounded transition-colors " +
								(linkRadius
									? "bg-emerald-500/20 text-emerald-300"
									: "bg-white/5 text-zinc-400 hover:bg-white/10 hover:text-white")
							}
							title={linkRadius ? "Unlink corners" : "Link corners"}
						>
							{linkRadius ? (
								<Link2 className="w-3 h-3" />
							) : (
								<Unlink className="w-3 h-3" />
							)}
						</button>
					</div>
					{linkRadius ? (
						<SliderInputRow
							label="Curve"
							value={bgRadius}
							min={0}
							max={120}
							step={1}
							unit="px"
							defaultValue={8}
							onChange={(v) => {
								(onPropertyChange as any)({
									boxRadius: v,
									boxRadiusTL: v,
									boxRadiusTR: v,
									boxRadiusBL: v,
									boxRadiusBR: v,
								});
							}}
							onReset={() => {
								(onPropertyChange as any)({
									boxRadius: 8,
									boxRadiusTL: 8,
									boxRadiusTR: 8,
									boxRadiusBL: 8,
									boxRadiusBR: 8,
								});
							}}
						/>
					) : (
						<>
							<SliderInputRow
								label="TL"
								value={bgRadiusTL}
								min={0}
								max={120}
								step={1}
								unit="px"
								defaultValue={bgRadius}
								onChange={(v) => onPropertyChange("boxRadiusTL", v)}
								onReset={() => onPropertyChange("boxRadiusTL", bgRadius)}
							/>
							<SliderInputRow
								label="TR"
								value={bgRadiusTR}
								min={0}
								max={120}
								step={1}
								unit="px"
								defaultValue={bgRadius}
								onChange={(v) => onPropertyChange("boxRadiusTR", v)}
								onReset={() => onPropertyChange("boxRadiusTR", bgRadius)}
							/>
							<SliderInputRow
								label="BL"
								value={bgRadiusBL}
								min={0}
								max={120}
								step={1}
								unit="px"
								defaultValue={bgRadius}
								onChange={(v) => onPropertyChange("boxRadiusBL", v)}
								onReset={() => onPropertyChange("boxRadiusBL", bgRadius)}
							/>
							<SliderInputRow
								label="BR"
								value={bgRadiusBR}
								min={0}
								max={120}
								step={1}
								unit="px"
								defaultValue={bgRadius}
								onChange={(v) => onPropertyChange("boxRadiusBR", v)}
								onReset={() => onPropertyChange("boxRadiusBR", bgRadius)}
							/>
						</>
					)}

					<SliderInputRow
						label="Border"
						value={bgBorderWidth}
						min={0}
						max={10}
						step={1}
						unit="px"
						defaultValue={0}
						onChange={(v) => onPropertyChange("boxBorderWidth", v)}
						onReset={() => onPropertyChange("boxBorderWidth", 0)}
					/>
					{bgBorderWidth > 0 && (
						<div className="flex items-center gap-1.5 px-1.5 py-0.5">
							<span className="text-[10px] text-muted-foreground w-12 flex-none">
								Border
							</span>
							<ColorChip
								value={bgBorderColor}
								onChange={(v) => onPropertyChange("boxBorderColor", v)}
								title="Border color"
							/>
							<HexInput
								value={bgBorderColor}
								onChange={(v) => onPropertyChange("boxBorderColor", v)}
								ariaLabel="Border color hex"
							/>
						</div>
					)}

					{/* NOTE: the Background Shadow (boxShadow2) UI was removed
						(product decision). Native parsing of boxShadow2 is kept for
						backward compatibility with existing projects; new edits can
						no longer enable it from the panel. Reset below still clears
						the flag so stale enabled shadows get turned off. */}

					{/* Reset to defaults */}
					<div className="px-1.5 pt-1 border-t border-border/30">
						<button
							type="button"
							onClick={() => {
								setLinkRadius(true);
								(onPropertyChange as any)({
									boxRadiusLinked: true,
									boxColor: "#000000",
									boxOpacity: 0.8,
									// TXT-016 (D4): word-mode reset targets per-word
									// pill padding (C defaults 8/4), never A values.
									boxPaddingX: wordMode ? 8 : 16,
									boxPaddingY: wordMode ? 4 : 8,
									boxRadius: 8,
									boxRadiusTL: 8,
									boxRadiusTR: 8,
									boxRadiusBL: 8,
									boxRadiusBR: 8,
									boxBlur: 0,
									boxBorderWidth: 0,
									boxBorderColor: "#ffffff",
									boxShadow2: { enabled: false, color: "#000000", x: 0, y: 2, blur: 8, opacity: 0.5 },
									boxStyle: "solid",
								});
							}}
							className="w-full text-[10px] text-muted-foreground hover:text-white py-1 px-2 rounded hover:bg-white/5 transition-colors"
						>
							Reset to defaults
						</button>
					</div>
		</SectionShell>
	);
};

export default BackgroundSection;
