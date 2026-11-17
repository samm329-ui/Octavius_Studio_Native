"use client";

/**
 * panels/components/audio-fx/AudioFxCard.tsx
 * ─────────────────────────────────────────────────────────────────────────────
 * The audio effect card — the visual redesign of an applied AUDIO effect in
 * the Effect Controls inspector.
 *
 * Presentation modes:
 *   - "sliders" (default)  Radix slider rows (all existing workspaces).
 *   - "rotary"             Hardware-style rotary controls for range params
 *                          (Audio Workspace only). Toggles/selects keep their
 *                          row presentation; the registry stays authoritative.
 *
 * VISUAL-ONLY contract: parameter names, ranges, defaults, presets, bypass,
 * keyframes, DSP and the graph math (computed by the NATIVE engine through the
 * `effect_curve` probe, drawn by AudioEffectGraph) are untouched. This
 * component changes presentation only.
 */

import { cn } from "@/lib/utils";
import React, { useState } from "react";
import { bindingRequirementsMet } from "../../../audio/automation/types";
import type {
	AudioEffectControl,
	AudioEffectDef,
} from "../../../data/audio-effects";
import { getAudioPresets } from "../../../data/audio-presets";
import type { AppliedEffect } from "../../../data/video-effects";
import { AudioEffectGraph, hasAudioEffectGraph } from "../audio-effect-graph";
import { useEffectParamKeyframes } from "../effect-keyframe-control";
import { ChevronDown } from "lucide-react";
import { FX } from "./tokens";
import {
	AdvancedRow,
	EffectHeader,
	PresetField,
} from "./primitives";
import { FxParamRowRenderer, type FxCardPresentation } from "./fx-param-row";
import type { RotarySize } from "./rotary-control";

export interface AudioFxCardProps {
	effect: AppliedEffect;
	def: AudioEffectDef;
	clipId: string;
	isMuted: boolean;
	bypassAll: boolean;
	kf: ReturnType<typeof useEffectParamKeyframes>;
	onToggleMute: () => void;
	onReset: () => void;
	/** Param edit — invalidates the applied-preset claim + auto-keyframes. */
	onParamChange: (key: string, value: number | string | boolean) => void;
	/** Gesture hooks — open and close the native gesture batch (one drag =
	 *  one undo entry). */
	onGestureBegin?: () => void;
	onGestureEnd?: () => void;
	/** Apply a preset with the ORIGINAL semantics: merge into current params
	 *  + stamp __preset (one dispatch, no auto-keyframing of preset values). */
	onApplyPreset: (presetId: string) => void;
	onClearPreset: () => void;
	onRemove?: () => void;
	onCopy?: () => void;
	/** Presentation layer. Defaults to "sliders" (all existing workspaces). */
	presentation?: FxCardPresentation;
	/** Knob size for the rotary presentation. */
	rotarySize?: RotarySize;
	/** Hide the stopwatch entirely (range-FX scope — the engine does not
	 *  honor range-effect automation lanes). Default true. */
	automation?: boolean;
}

export const AudioFxCard: React.FC<AudioFxCardProps> = ({
	effect,
	def,
	clipId,
	isMuted,
	bypassAll,
	kf,
	onToggleMute,
	onReset,
	onParamChange,
	onGestureBegin,
	onGestureEnd,
	onApplyPreset,
	onClearPreset,
	onRemove,
	onCopy,
	presentation = "sliders",
	rotarySize = "compact",
	automation = true,
}) => {
	const [collapsed, setCollapsed] = useState(false);
	const [advancedOpen, setAdvancedOpen] = useState(false);
	const [graphOpen, setGraphOpen] = useState(true);
	const params = (effect.params ?? {}) as Record<string, unknown>;
	const disabled = isMuted || bypassAll;
	const isRotary = presentation === "rotary";

	const visible = def.controls.filter((ctrl: AudioEffectControl) =>
		bindingRequirementsMet(ctrl.requires, params as Record<string, any>),
	);
	const primary = visible.filter((c) => !c.advanced);
	const secondary = visible.filter((c) => c.advanced);
	const presets = getAudioPresets(def.kind);
	const appliedPresetId =
		typeof params.__preset === "string" ? (params.__preset as string) : "";
	const appliedPreset = presets.find((p) => p.id === appliedPresetId);

	const renderRow = (ctrl: AudioEffectControl) => (
		<FxParamRowRenderer
			key={ctrl.key}
			ctrl={ctrl}
			params={params}
			disabled={disabled}
			presentation={presentation}
			rotarySize={rotarySize}
			kf={kf}
			automation={automation}
			onParamChange={onParamChange}
			onGestureBegin={onGestureBegin}
			onGestureEnd={onGestureEnd}
		/>
	);

	// Rotary layout: range controls in a wrap grid, toggles/selects below.
	const rotaryPrimary = primary.filter((c) => c.type === "range");
	const rotaryPrimaryMixed = primary.filter((c) => c.type !== "range");
	const rotarySecondary = secondary.filter((c) => c.type === "range");
	const rotarySecondaryMixed = secondary.filter((c) => c.type !== "range");

	return (
		// No card chrome — the effect lives directly in the inspector, separated
		// by the panel's standard hairline (same pattern as the video rows).
		<div
			className={cn(
				"border-b border-[rgba(255,255,255,0.06)] last:border-b-0 pb-1",
				isMuted && "opacity-50",
			)}
		>
			<div style={{ padding: `0 ${FX.space.cardPadX}px 2px` }}>
				<EffectHeader
					name={def.name}
					muted={isMuted}
					collapsed={collapsed}
					onToggleCollapsed={() => setCollapsed((c) => !c)}
					onToggleMuted={onToggleMute}
					onReset={onReset}
					onCopy={onCopy}
					onRemove={onRemove}
				/>

				{!collapsed && (
					<>
						{/* Graph — full width, 8px above and below (spec §21). */}
						{hasAudioEffectGraph(def.kind) && (
							<div
								className="sticky z-[5] -mx-1 px-1 py-0.5 border-b border-[#20222D]"
								style={{ top: 0, background: FX.surface.card, marginBottom: 4 }}
							>
								<div className="flex items-center justify-between px-0.5 pb-0.5">
									<span className="text-[8px]" style={{ color: FX.text.meta }}>
										{graphOpen ? "Graph" : "Graph (hidden)"}
									</span>
									<button
										type="button"
										onClick={() => setGraphOpen((v) => !v)}
										title={graphOpen ? "Collapse graph" : "Expand graph"}
										className="w-4 h-4 rounded flex items-center justify-center hover:bg-white/5"
										style={{ color: FX.text.meta }}
									>
										<ChevronDown
											className={cn("w-3 h-3 transition-transform", !graphOpen && "-rotate-90")}
										/>
									</button>
								</div>
								{graphOpen && (
									<div style={{ marginBottom: FX.space.graphToParams - 6 }}>
										<AudioEffectGraph
											clipId={clipId}
											effectId={effect.id}
											kind={def.kind}
											params={params as Record<string, any>}
										/>
									</div>
								)}
							</div>
						)}

						{/* Preset */}
						{presets.length > 0 && (
							<div style={{ marginBottom: 2 }}>
								<PresetField
									presets={presets}
									appliedId={appliedPresetId}
									appliedName={appliedPreset?.name}
									disabled={disabled}
									onApply={onApplyPreset}
									onClear={onClearPreset}
								/>
							</div>
						)}

						{/* Primary parameter rows / rotary grid */}
						{isRotary ? (
							<>
								<div className="flex flex-wrap items-start gap-x-0.5 gap-y-2 px-0.5 py-1">
									{rotaryPrimary.map(renderRow)}
								</div>
								<div className="space-y-[3px]">{rotaryPrimaryMixed.map(renderRow)}</div>
							</>
						) : (
							<div className="space-y-[3px]">{primary.map(renderRow)}</div>
						)}

						{/* Advanced — ONE separator, collapsed by default */}
						{secondary.length > 0 && (
							<AdvancedRow
								label={`Advanced (${secondary.length})`}
								open={advancedOpen}
								onToggle={() => setAdvancedOpen((o) => !o)}
							>
								{isRotary ? (
									<>
										<div className="flex flex-wrap items-start gap-x-0.5 gap-y-2 px-0.5 py-1">
											{rotarySecondary.map(renderRow)}
										</div>
										<div className="space-y-[3px]">{rotarySecondaryMixed.map(renderRow)}</div>
									</>
								) : (
									secondary.map(renderRow)
								)}
							</AdvancedRow>
						)}
					</>
				)}
			</div>
		</div>
	);
};

export default AudioFxCard;
