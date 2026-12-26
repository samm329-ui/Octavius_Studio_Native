// Part 2 of the split module (mechanical; logic unchanged).
import type { EffectsSectionProps } from "./part_01";
import { ColorChip, EffectLayerRow, HexInput } from "./part_01";
import { X } from "lucide-react";
import React, { useState, useEffect, useRef } from "react";
import { SliderInputRow } from "../slider-input-row";
import { SectionShell } from "@/components/ui/section-renderer";


export const EffectsSection: React.FC<EffectsSectionProps> = ({
	details,
	onPropertyChange,
}) => {
	const [openRow, setOpenRow] = useState<
		"shadow" | "glow" | "stroke" | null
	>(null);

	// -- Shadow ---------------------------------------------------------
	const shadow = (details.effects?.shadow as any) ?? {
		enabled: false,
		layers: [],
	};
	const shadowLayers: any[] = shadow.layers ?? [];
	const ensureShadowLayer = (): any => ({
		x: 2,
		y: 2,
		blur: 4,
		color: "#000000",
		opacity: 0.5,
		enabled: true,
	});
	const updateShadow = (patch: any) => {
		const next = {
			enabled: !!shadow.enabled,
			layers: shadowLayers.length > 0 ? shadowLayers : [ensureShadowLayer()],
		};
		if (patch.layers) next.layers = patch.layers;
		if (patch.enabled !== undefined) next.enabled = patch.enabled;
		// Deep-merge at the effects level: engine UPDATE_CLIP shallow-merges
		// `details`, so sending only `{shadow}` would wipe stroke/glow.
		// Preserve sibling effects explicitly.
		const base: any = (details.effects as any) ?? {};
		onPropertyChange("effects", { ...base, shadow: next });
	};
	const addShadowLayer = () => {
		updateShadow({ layers: [...shadowLayers, ensureShadowLayer()] });
	};
	const removeShadowLayer = (i: number) => {
		const layers = shadowLayers.filter((_, idx) => idx !== i);
		updateShadow({ layers: layers.length ? layers : [ensureShadowLayer()] });
	};
	const patchShadowLayer = (i: number, patch: any) => {
		const next = shadowLayers.map((l, idx) =>
			idx === i ? { ...l, ...patch } : l,
		);
		updateShadow({ layers: next });
	};

	// -- Glow -----------------------------------------------------------
	const glow = (details.effects?.glow as any) ?? {
		enabled: false,
		layers: [],
	};
	const glowLayers: any[] = glow.layers ?? [];
	const ensureGlowLayer = () => ({
		color: "#FFFFFF",
		blur: 18,
		intensity: 1,
		spread: 0,
		opacity: 1,
		enabled: true,
	});
	const updateGlow = (patch: any) => {
		const next = {
			enabled: !!glow.enabled,
			layers: glowLayers.length > 0 ? glowLayers : [ensureGlowLayer()],
		};
		if (patch.layers) next.layers = patch.layers;
		if (patch.enabled !== undefined) next.enabled = patch.enabled;
		const base: any = (details.effects as any) ?? {};
		onPropertyChange("effects", { ...base, glow: next });
	};
	const addGlowLayer = () =>
		updateGlow({ layers: [...glowLayers, ensureGlowLayer()] });
	const removeGlowLayer = (i: number) => {
		const layers = glowLayers.filter((_, idx) => idx !== i);
		updateGlow({ layers: layers.length ? layers : [ensureGlowLayer()] });
	};
	const patchGlowLayer = (i: number, patch: any) => {
		const next = glowLayers.map((l, idx) =>
			idx === i ? { ...l, ...patch } : l,
		);
		updateGlow({ layers: next });
	};

	// -- Stroke ---------------------------------------------------------
	const stroke = (details.effects?.stroke as any) ?? {
		enabled: false,
		layers: [],
	};
	const strokeLayers: any[] = stroke.layers ?? [];
	const ensureStrokeLayer = () => ({
		color: "#000000",
		width: 2,
		opacity: 1,
		enabled: true,
	});
	const updateStroke = (patch: any) => {
		const next = {
			enabled: !!stroke.enabled,
			layers: strokeLayers.length > 0 ? strokeLayers : [ensureStrokeLayer()],
		};
		if (patch.layers) next.layers = patch.layers;
		if (patch.enabled !== undefined) next.enabled = patch.enabled;
		const base: any = (details.effects as any) ?? {};
		onPropertyChange("effects", { ...base, stroke: next });
	};
	const addStrokeLayer = () =>
		updateStroke({ layers: [...strokeLayers, ensureStrokeLayer()] });
	const removeStrokeLayer = (i: number) => {
		const layers = strokeLayers.filter((_, idx) => idx !== i);
		updateStroke({ layers: layers.length ? layers : [ensureStrokeLayer()] });
	};
	const patchStrokeLayer = (i: number, patch: any) => {
		const next = strokeLayers.map((l, idx) =>
			idx === i ? { ...l, ...patch } : l,
		);
		updateStroke({ layers: next });
	};

	// NOTE: the Outline effect UI was removed (product decision). Native
	// parsing of `effects.outline` layers is kept for backward compatibility
	// with existing projects; new edits can no longer create outline layers.

	return (
		<SectionShell title="Effects" defaultOpen>
					{/* ---- Shadow ---- */}
					<EffectLayerRow
						title="Text Shadow"
						enabled={Boolean(shadow.enabled)}
						onToggle={(v) => updateShadow({ enabled: v })}
						open={openRow === "shadow"}
						onOpenChange={(v) => setOpenRow(v ? "shadow" : null)}
						layers={shadowLayers.length}
						onAddLayer={addShadowLayer}
					>
						{shadowLayers.map((l, i) => (
							<div
								key={i}
								className="border border-border/20 rounded p-1.5 mb-1 flex flex-col gap-0.5"
							>
								<div className="flex items-center justify-between text-[9px] text-muted-foreground">
									<span>Layer {i + 1}</span>
									{shadowLayers.length > 1 && (
										<button
											type="button"
											onClick={() => removeShadowLayer(i)}
											className="text-[9px] text-red-300 hover:text-red-200"
										>
											Remove
										</button>
									)}
								</div>
								<div className="flex items-center gap-1.5">
									<span className="text-[10px] text-muted-foreground w-12 flex-none">
										Color
									</span>
									<ColorChip
										value={l.color}
										onChange={(v) => patchShadowLayer(i, { color: v })}
										title="Shadow color"
									/>
									<HexInput
										value={l.color}
										onChange={(v) => patchShadowLayer(i, { color: v })}
										ariaLabel={`Shadow layer ${i + 1} color hex`}
									/>
								</div>
								<SliderInputRow
									label="Opacity"
									value={Math.round((l.opacity ?? 0.5) * 100)}
									min={0}
									max={100}
									step={1}
									unit="%"
									defaultValue={50}
									onChange={(v) => patchShadowLayer(i, { opacity: v / 100 })}
									onReset={() => patchShadowLayer(i, { opacity: 0.5 })}
								/>
								<SliderInputRow
									label="Pos X"
									value={l.x ?? 2}
									min={-50}
									max={50}
									step={1}
									unit="px"
									defaultValue={2}
									onChange={(v) => patchShadowLayer(i, { x: v })}
									onReset={() => patchShadowLayer(i, { x: 2 })}
								/>
								<SliderInputRow
									label="Pos Y"
									value={l.y ?? 2}
									min={-50}
									max={50}
									step={1}
									unit="px"
									defaultValue={2}
									onChange={(v) => patchShadowLayer(i, { y: v })}
									onReset={() => patchShadowLayer(i, { y: 2 })}
								/>
								<SliderInputRow
									label="Blur"
									value={l.blur ?? 4}
									min={0}
									max={50}
									step={1}
									unit="px"
									defaultValue={4}
									onChange={(v) => patchShadowLayer(i, { blur: v })}
									onReset={() => patchShadowLayer(i, { blur: 4 })}
								/>
							</div>
						))}
					</EffectLayerRow>

					{/* ---- Glow ---- */}
					<EffectLayerRow
						title="Glow"
						enabled={Boolean(glow.enabled)}
						onToggle={(v) => updateGlow({ enabled: v })}
						open={openRow === "glow"}
						onOpenChange={(v) => setOpenRow(v ? "glow" : null)}
						layers={glowLayers.length}
						onAddLayer={addGlowLayer}
					>
						{glowLayers.map((l, i) => (
							<div
								key={i}
								className="border border-border/20 rounded p-1.5 mb-1 flex flex-col gap-0.5"
							>
								<div className="flex items-center justify-between text-[9px] text-muted-foreground">
									<span>Layer {i + 1}</span>
									{glowLayers.length > 1 && (
										<button
											type="button"
											onClick={() => removeGlowLayer(i)}
											className="text-[9px] text-red-300 hover:text-red-200"
										>
											Remove
										</button>
									)}
								</div>
								<div className="flex items-center gap-1.5">
									<span className="text-[10px] text-muted-foreground w-12 flex-none">
										Color
									</span>
									<ColorChip
										value={l.color}
										onChange={(v) => patchGlowLayer(i, { color: v })}
										title="Glow color"
									/>
									<HexInput
										value={l.color}
										onChange={(v) => patchGlowLayer(i, { color: v })}
										ariaLabel={`Glow layer ${i + 1} color hex`}
									/>
								</div>
								<SliderInputRow
									label="Blur"
									value={l.blur ?? 18}
									min={0}
									max={50}
									step={1}
									unit="px"
									defaultValue={18}
									onChange={(v) => patchGlowLayer(i, { blur: v })}
									onReset={() => patchGlowLayer(i, { blur: 18 })}
								/>
								<SliderInputRow
									label="Intensity"
									value={Math.round((l.intensity ?? 1) * 100)}
									min={0}
									max={300}
									step={1}
									unit="%"
									defaultValue={100}
									onChange={(v) => patchGlowLayer(i, { intensity: v / 100 })}
									onReset={() => patchGlowLayer(i, { intensity: 1 })}
								/>
								<SliderInputRow
									label="Spread"
									value={l.spread ?? 0}
									min={0}
									max={50}
									step={1}
									unit="px"
									defaultValue={0}
									onChange={(v) => patchGlowLayer(i, { spread: v })}
									onReset={() => patchGlowLayer(i, { spread: 0 })}
								/>
								<SliderInputRow
									label="Opacity"
									value={Math.round((l.opacity ?? 1) * 100)}
									min={0}
									max={100}
									step={1}
									unit="%"
									defaultValue={100}
									onChange={(v) => patchGlowLayer(i, { opacity: v / 100 })}
									onReset={() => patchGlowLayer(i, { opacity: 1 })}
								/>
							</div>
						))}
					</EffectLayerRow>

					{/* ---- Stroke ---- */}
					<EffectLayerRow
						title="Stroke"
						enabled={Boolean(stroke.enabled)}
						onToggle={(v) => updateStroke({ enabled: v })}
						open={openRow === "stroke"}
						onOpenChange={(v) => setOpenRow(v ? "stroke" : null)}
						layers={strokeLayers.length}
						onAddLayer={addStrokeLayer}
					>
						{strokeLayers.map((l, i) => (
							<div
								key={i}
								className="border border-border/20 rounded p-1.5 mb-1 flex flex-col gap-0.5"
							>
								<div className="flex items-center justify-between text-[9px] text-muted-foreground">
									<span>Layer {i + 1}</span>
									{strokeLayers.length > 1 && (
										<button
											type="button"
											onClick={() => removeStrokeLayer(i)}
											className="text-[9px] text-red-300 hover:text-red-200"
										>
											Remove
										</button>
									)}
								</div>
								<div className="flex items-center gap-1.5">
									<span className="text-[10px] text-muted-foreground w-12 flex-none">
										Color
									</span>
									<ColorChip
										value={l.color}
										onChange={(v) => patchStrokeLayer(i, { color: v })}
										title="Stroke color"
									/>
									<HexInput
										value={l.color}
										onChange={(v) => patchStrokeLayer(i, { color: v })}
										ariaLabel={`Stroke layer ${i + 1} color hex`}
									/>
								</div>
								<SliderInputRow
									label="Thickness"
									value={l.width ?? 2}
									min={0}
									max={20}
									step={0.5}
									unit="px"
									defaultValue={2}
									onChange={(v) => patchStrokeLayer(i, { width: v })}
									onReset={() => patchStrokeLayer(i, { width: 2 })}
								/>
								<SliderInputRow
									label="Opacity"
									value={Math.round((l.opacity ?? 1) * 100)}
									min={0}
									max={100}
									step={1}
									unit="%"
									defaultValue={100}
									onChange={(v) => patchStrokeLayer(i, { opacity: v / 100 })}
									onReset={() => patchStrokeLayer(i, { opacity: 1 })}
								/>
							</div>
						))}
					</EffectLayerRow>
		</SectionShell>
	);
};

export default EffectsSection;
