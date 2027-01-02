"use client";

import { Clock } from "lucide-react";
import React, { useCallback, useEffect } from "react";
import { updateTransform } from "../engine/commands";
import { useEngineSelector } from "../engine/engine-provider";
import { selectActiveClip, selectSelection } from "../engine/selectors";
import { ensureTextFaces } from "../utils/fonts";
import { dispatchTextCommands, textPropertiesCommand } from "./utils/native-text-properties";
import { useTextSliderGesture } from "./utils/use-text-slider-gesture";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@/components/ui/tooltip";
import { AlertTriangle, Scissors } from "lucide-react";
import { AnimationsSection } from "./components/animations-section";
import { BackgroundSection } from "./components/background-section";
import { ColorsSection } from "./components/colors-section";
import { EffectsSection } from "./components/effects-section";
import { FormatSection } from "./components/format-section";
import { PresetsSection } from "./components/presets-section";
import { TextSection } from "./components/text-section";
import { TransformSection } from "./components/transform-section";

const TextPropertiesPanel: React.FC = () => {
	const clip = useEngineSelector(selectActiveClip);
	const selection = useEngineSelector(selectSelection);
	const allClips = useEngineSelector((p: any) => p.clips || {});

	// For multi-selection: use first selected clip for display
	const activeClip = clip ?? (selection.length > 0 ? allClips[selection[0]] ?? null : null);
	const clipId = activeClip?.id ?? null;
	const selectedClipIds = selection.length > 0 ? selection : (clipId ? [clipId] : []);

	const onSliderPointerDown = useTextSliderGesture(JSON.stringify(selectedClipIds));

	useEffect(() => {
		const details = activeClip?.details;
		if (!details) return;
		void ensureTextFaces(details);
	}, [
		activeClip?.id,
		activeClip?.details?.fontFamily,
		activeClip?.details?.fontWeight,
		activeClip?.details?.fontStyle,
		activeClip?.details?.wordFontFamilies,
		activeClip?.details?.wordWeights,
		activeClip?.details?.wordFontStyles,
	]);

	const dispatchEdit = useCallback(
		(property: string | Record<string, unknown>, value?: any) => {
			const patch = typeof property === "string" ? { [property]: value } : property;
			if (typeof property === "string" && property === "quickStyle" && typeof value === "string") {
				void dispatchTextCommands(selectedClipIds.map((clipId) => ({
					type: "EDIT_TEXT" as const, payload: { clipId, edit: { kind: "quickStyle" as const, presetId: value } },
				})));
				return;
			}
			void dispatchTextCommands(selectedClipIds.map((id) => textPropertiesCommand(id, patch)));
		},
		[selectedClipIds],
	);

	const handleTransform = useCallback(
		(property: string, value: number) => {
			if (selectedClipIds.length === 0) return;
			void dispatchTextCommands(selectedClipIds.map(id => updateTransform(id, { [property]: value })));
		},
		[selectedClipIds],
	);

	if (!activeClip) {
		return (
			<div className="flex flex-col items-center justify-center h-full text-muted-foreground text-[9px] gap-1 px-2 text-center">
				<Clock className="w-4 h-4 opacity-40" />
				<p>Select a text or caption clip</p>
			</div>
		);
	}

	// Subtitle/caption layers are edited from the Subtitle tab. The Text tab
	// stays visible in the bar so the user can still reach it, but it is
	// intentionally empty for caption clips.
	if (activeClip.type === "caption") {
		return (
			<div className="flex flex-col h-full min-h-0">
				<div className="flex items-center justify-between px-1.5 py-1.5 border-b border-border/35 shrink-0">
					<span
						className="text-[10px] font-medium truncate max-w-[80px]"
						title={activeClip.name ?? "Subtitle"}
					>
						{activeClip.name ?? "Subtitle"}
					</span>
					<span className="text-[8px] text-muted-foreground shrink-0">
						{activeClip.type?.toUpperCase()}
					</span>
				</div>
				<div className="flex-1 flex flex-col items-center justify-center text-muted-foreground text-[9px] gap-1 px-2 text-center">
					<p>Subtitle / caption layers are edited in the Subtitle tab.</p>
				</div>
			</div>
		);
	}

	const details = (activeClip.details ?? {}) as Record<string, any>;
	return (
		<div onPointerDownCapture={onSliderPointerDown} className="flex flex-col h-full overflow-hidden text-foreground text-[10px] gap-[2px] leading-[12px] px-[4px]">
			{/* Header */}
			<div className="flex items-center justify-between px-1.5 py-1.5 border-b border-border/35 shrink-0">
				<span
					className="text-[10px] font-medium truncate max-w-[80px]"
					title={selectedClipIds.length > 1 ? `${selectedClipIds.length} clips` : (activeClip.name ?? "Text")}
				>
					{selectedClipIds.length > 1 ? `${selectedClipIds.length} clips` : (activeClip.name ?? "Text")}
				</span>
				<span className="text-[8px] text-muted-foreground shrink-0">
					{activeClip.type?.toUpperCase()}
				</span>
			</div>
			{selectedClipIds.length > 1 && (
				<div className="px-1.5 py-1 border-b border-border/35 text-[8px] text-amber-200/80 shrink-0">
					Showing first of {selectedClipIds.length} selected — edits apply to all {selectedClipIds.length}. Displayed values are from the first selected clip.
				</div>
			)}

			{/* Scrollable Content */}
			<div className="flex-1 overflow-y-auto overflow-x-hidden no-scrollbar">
				<TextSection
					key={clipId}
					clipId={clipId}
					clipIds={selectedClipIds}
					details={details}
					onPropertyChange={dispatchEdit}
					onPropertyPatch={dispatchEdit}
				/>

				<PresetsSection
					clipIds={selectedClipIds}
					details={details}
					onPropertyChange={dispatchEdit}
				/>

				<FormatSection
					details={details}
					onPropertyChange={dispatchEdit}
				/>

				<ColorsSection
					details={details}
					onPropertyChange={dispatchEdit}
				/>

				<EffectsSection
					details={details}
					onPropertyChange={dispatchEdit}
				/>

				<BackgroundSection
					details={details}
					onPropertyChange={dispatchEdit}
				/>

				<TransformSection
					clipId={clipId}
					clip={activeClip}
					onTransformChange={handleTransform}
					onUniformScaleChange={(percent) => {
						void dispatchTextCommands(selectedClipIds.map((clipId) => ({
							type: "EDIT_TEXT" as const, payload: { clipId, edit: { kind: "uniformScale" as const, percent } },
						})));
					}}
					onPropertyChange={dispatchEdit}
				/>

				<AnimationsSection clipId={clipId} clipIds={selectedClipIds} clip={activeClip} />
			</div>
		</div>
	);
};

export default TextPropertiesPanel;
