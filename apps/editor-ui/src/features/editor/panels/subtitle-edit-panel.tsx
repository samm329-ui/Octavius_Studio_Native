"use client";

import React, { useCallback, useEffect, useState } from "react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useEngineSelector } from "../engine/engine-provider";
import { selectClipsMap } from "../engine/selectors";
import { updateTransform } from "../engine/commands";
import { resolvePerWordEffect } from "./utils/per-word-effects";
import { dispatchTextCommands, textPropertiesCommand, textWordTarget } from "./utils/native-text-properties";
import { drainPendingNativeDispatches } from "../bridge/dispatch-facade";
import { invokeNative } from "../bridge/native-event-bridge";
import { showEditorNotice } from "../editor-notice";
import { useTextSliderGesture } from "./utils/use-text-slider-gesture";


import { TextSection } from "./components/text-section";
import { TransformSection } from "./components/transform-section";
import { SpacingSection } from "./components/spacing-section";
import { EffectsSection } from "./components/effects-section";
import { FormatSection } from "./components/format-section";
import { ColorsSection } from "./components/colors-section";
import { BackgroundSection } from "./components/background-section";
import { LayoutSection } from "./components/layout-section";
import CaptionPreview from "./caption-preview";

interface SubtitleEditPanelProps {
	clipIds: string[];
	details: Record<string, any>;
}

interface WordData {
	word: string;
	start: number;
	end: number;
	is_power?: boolean;
	is_keyword?: boolean;
}

export interface Selection {
	type: "caption" | "line" | "word" | "multi-word";
	wordIndices: number[];
	lineIndex?: number;
}

export default function SubtitleEditPanel({
	clipIds,
	details,
}: SubtitleEditPanelProps) {
	const safeClipIds = Array.isArray(clipIds) ? clipIds : (clipIds ? [clipIds] : []);
	const onSliderPointerDown = useTextSliderGesture(JSON.stringify(safeClipIds));
	const firstClipId = safeClipIds[0] ?? '';
	const clipsMap = useEngineSelector(selectClipsMap);
	const firstClip = firstClipId ? clipsMap[firstClipId] : null;
	const [exporting, setExporting] = useState(false);
	const exportCaptions = useCallback(async (format: "srt" | "vtt") => {
		setExporting(true);
		try {
			if (!(await drainPendingNativeDispatches())) throw new Error("Pending edits could not be confirmed.");
			const request = invokeNative<string | null>("octavius_caption_export", { format });
			if (!request) throw new Error("Caption export requires the desktop editor.");
			await request;
		} catch (error) {
			showEditorNotice(`Caption export failed: ${error instanceof Error ? error.message : String(error)}`);
		} finally {
			setExporting(false);
		}
	}, []);

	const dispatchToAllTransform = useCallback(
		(patch: Record<string, unknown>) => {
			void dispatchTextCommands(safeClipIds.map(id => updateTransform(id, patch)));
		},
		[safeClipIds],
	);


	// Selection state for the caption preview. When `type` is "caption"
	// the panel sliders apply to the whole caption; when it is "line" /
	// "word" / "multi-word" the sliders apply only to the selected
	// indices via the per-word data maps.
	const [selection, setSelection] = useState<Selection>({
		type: "caption",
		wordIndices: [],
	});

	// Multi-edit guard: when more than one clip is selected, drop the
	// per-word selection so all property changes apply to whole
	// captions across every selected clip. We use the functional setter
	// so this only depends on the selection count, not on selection itself.
	useEffect(() => {
		const count = safeClipIds.length;
		if (count <= 1) return;
		setSelection((prev) =>
			prev.type === 'caption' && prev.wordIndices.length === 0
				? prev
				: { type: 'caption', wordIndices: [] }
		);
	}, [safeClipIds.length]);

	// Reset to caption-level selection whenever the applied preset
	// changes. Presets clear all per-word overrides, so leaving a
	// per-word selection active would silently route the next slider
	// edit into the (now empty) per-word map and the user would see
	// "the slider doesn't work" with no visible feedback.
	useEffect(() => {
		const appliedId = (details as any)?.appliedTemplateId as
			| string
			| undefined;
		if (!appliedId) return;
		setSelection((prev) =>
			prev.type === 'caption' && prev.wordIndices.length === 0
				? prev
				: { type: 'caption', wordIndices: [] }
		);
		// We intentionally only depend on the template id, not on the
		// full details object, so unrelated re-renders don't churn the
		// selection state.
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [(details as any)?.appliedTemplateId]);

	// Editing the text box re-tokenizes `details.words`, which shifts or
	// removes word indices. Clamp the current selection so it never points
	// at a word that no longer exists. Valid indices are kept; when nothing
	// valid remains the selection falls back to caption-level.
	const wordCount =
		((details as any)?.words as WordData[] | undefined)?.length ?? 0;
	useEffect(() => {
		setSelection((prev) => {
			if (prev.type === "caption") return prev;

			const clamped = prev.wordIndices.filter(
				(i) => i >= 0 && i < wordCount,
			);

			if (clamped.length === prev.wordIndices.length) {
				return prev;
			}

			return clamped.length > 0
				? { ...prev, wordIndices: clamped }
				: { type: "caption", wordIndices: [] };
		});
	}, [wordCount]);

	const updateProp = useCallback(
		(keyOrPatch: string | Record<string, unknown>, outerValue?: unknown) => {
			const patch = typeof keyOrPatch === "string" ? { [keyOrPatch]: outerValue } : keyOrPatch;
			const perWord = selection.type !== "caption" && selection.wordIndices.length > 0;
			const target = perWord ? textWordTarget(details, selection.wordIndices) : null;
			if (perWord && !target) return;
			let commands;
			if (typeof keyOrPatch === "string" && keyOrPatch === "wordBehavior") {
				commands = safeClipIds.map((clipId) => ({
					type: "EDIT_TEXT" as const, payload: { clipId, edit: { kind: "layout" as const, patch: outerValue as Record<string, unknown> } },
				}));
			} else if (typeof keyOrPatch === "string" && keyOrPatch === "wordRole") {
				const role = outerValue as { index: number; enabled: boolean };
				const word = textWordTarget(details, [role.index]);
				if (!word) return;
				commands = safeClipIds.map((clipId) => ({
					type: "EDIT_TEXT" as const, payload: { clipId, edit: { kind: "wordRole" as const, ...word, role: "power" as const, enabled: role.enabled } },
				}));
			} else {
				commands = safeClipIds.map((id) => textPropertiesCommand(id, patch, target));
			}
			void dispatchTextCommands(commands);
		},
		[safeClipIds, selection, details],
	);

	const handleTransform = useCallback(
		(property: string, value: number) => {
			if (selection.type !== "caption" && selection.wordIndices.length > 0 &&
				["x", "y", "rotate", "scaleX"].includes(property)) {
				updateProp("transform." + property, value);
				return;
			}
			dispatchToAllTransform({ [property]: value });
		},
		[selection, updateProp, dispatchToAllTransform],
	);

	const handleOpacity = useCallback(
		(value: number) => {
			const normalized = Math.min(1, Math.max(0, value / 100));
			dispatchToAllTransform({ opacity: normalized });
		},
		[dispatchToAllTransform],
	);

	const hasWordSelection =
		selection.type !== "caption" && selection.wordIndices.length > 0;

	// Build a "resolved" details object that overlays per-word overrides
	// for the current selection onto the global caption details. This
	// lets each section component display the correct values for the
	// selected word(s) without needing to know about per-word maps.
	const resolvedDetails = (() => {
		if (!hasWordSelection) return details;

		const idx = selection.wordIndices;
		const first = idx[0];

		// Helper: read from per-word map or fall back to global.
		const pw = <T,>(map: Record<number, T> | undefined, global: T): T =>
			map?.[first] ?? global;

		const wordColors = (details.wordColors as Record<number, string>) ?? {};
		const wordWeights = (details.wordWeights as Record<number, string>) ?? {};
		const wordFontStyles = (details.wordFontStyles as Record<number, string>) ?? {};
		const wordDecorations = (details.wordDecorations as Record<number, string>) ?? {};
		const wordSizes = (details.wordSizes as Record<number, number>) ?? {};
		const wordLetterSpacings = (details.wordLetterSpacings as Record<number, string>) ?? {};
		const wordWordSpacings = (details.wordWordSpacings as Record<number, number>) ?? {};
		const wordOpacities = (details.wordOpacities as Record<number, number>) ?? {};
		const wordFontFamilies = (details.wordFontFamilies as Record<number, string>) ?? {};
		const wordTextTransforms = (details.wordTextTransforms as Record<number, string>) ?? {};
		const wordTextAligns = (details.wordTextAligns as Record<number, string>) ?? {};
		const wordGradients = (details.wordGradients as Record<number, any>) ?? {};
		const wordXs = (details.wordXs as Record<number, number>) ?? {};
		const wordYs = (details.wordYs as Record<number, number>) ?? {};
		const wordRotations = (details.wordRotations as Record<number, number>) ?? {};
		const wordScales = (details.wordScales as Record<number, number>) ?? {};
		const wordBgs = (details.wordBackgrounds as Record<number, Record<string, unknown>>) ?? {};
		const wbg = wordBgs[first];

		const bgProps: Record<string, unknown> = {};
		if (wbg) {
			const boxKeys = [
				"boxBackgroundEnabled", "boxColor", "boxOpacity",
				"boxPaddingX", "boxPaddingY", "boxRadius",
				"boxRadiusTL", "boxRadiusTR", "boxRadiusBL", "boxRadiusBR",
				"boxRadiusLinked", "boxBlur", "boxBorderWidth", "boxBorderColor",
				"boxShadow2", "boxStyle",
				"boxGradientColorA", "boxGradientColorB", "boxGradientAngle", "boxGradientType",
			];
			for (const k of boxKeys) {
				if (wbg[k] !== undefined) bgProps[k] = wbg[k];
			}
		}

		// Resolve per-word effects: merge the selected word's effect
		// enabled/layers state into the effects object so the
		// EffectsSection reads the correct toggle state.
		const wordShadowsMap = (details.wordShadows as Record<number, any>) ?? {};
		const wordGlowsMap = (details.wordGlows as Record<number, any>) ?? {};
		const wordStrokesMap = (details.wordStrokes as Record<number, any>) ?? {};
		const wordOutlinesMap = (details.wordOutlines as Record<number, any>) ?? {};

		const resolvedEffects = { ...(details.effects ?? {}) } as Record<string, any>;
		const resolvedShadow = resolvePerWordEffect(wordShadowsMap, first);
		if (resolvedShadow) resolvedEffects.shadow = resolvedShadow;
		const resolvedGlow = resolvePerWordEffect(wordGlowsMap, first);
		if (resolvedGlow) resolvedEffects.glow = resolvedGlow;
		const resolvedStroke = resolvePerWordEffect(wordStrokesMap, first);
		if (resolvedStroke) resolvedEffects.stroke = resolvedStroke;
		const resolvedOutline = resolvePerWordEffect(wordOutlinesMap, first);
		if (resolvedOutline) resolvedEffects.outline = resolvedOutline;

		return {
			...details,
			...bgProps,
			effects: resolvedEffects,
			color: pw(wordColors, details.color),
			fontWeight: pw(wordWeights, details.fontWeight),
			fontStyle: pw(wordFontStyles, details.fontStyle),
			textDecoration: pw(wordDecorations, details.textDecoration),
			fontSize: pw(wordSizes, details.fontSize),
			letterSpacing: pw(wordLetterSpacings, details.letterSpacing),
			wordSpacing: pw(wordWordSpacings, details.wordSpacing),
			opacity: pw(wordOpacities, details.opacity),
			fontFamily: pw(wordFontFamilies, details.fontFamily),
			textTransform: pw(wordTextTransforms, details.textTransform),
			textAlign: pw(wordTextAligns, details.textAlign),
			textGradient: pw(wordGradients, details.textGradient),
		};
	})();

	return (
		<ScrollArea onPointerDownCapture={onSliderPointerDown} className="flex-1 overflow-y-auto overflow-x-hidden no-scrollbar">
			<div className="flex flex-col gap-1 py-1">
				<div className="flex items-center gap-2 px-1.5 py-1 text-[10px]">
					<span>Export all captions</span>
					{(["srt", "vtt"] as const).map((format) => (
						<button key={format} type="button" disabled={exporting}
							className="rounded border border-border px-2 py-1 disabled:opacity-50"
							onClick={() => void exportCaptions(format)}>{format.toUpperCase()}</button>
					))}
				</div>
				{/*  TEXT + CAPTION PREVIEW  */}
				<TextSection
					key={firstClipId}
					clipId={firstClipId}
					clipIds={safeClipIds}
					details={resolvedDetails}
					onPropertyChange={updateProp}
						onPropertyPatch={updateProp}
					showQuickStyles={false}
					beforeContent={
						<div className="border-b border-border/30 pb-2 mb-1">
							<div className="flex items-center gap-1 w-full px-1.5 py-1 text-[10px] font-medium text-muted-foreground">
								<span className="truncate">
									Caption Preview
								</span>
								{selection.wordIndices.length > 1 && (
									<span className="text-[8px] text-amber-200/80 truncate">
										Showing word {selection.wordIndices[0] + 1} of {selection.wordIndices.length} selected — edits apply to all selected words.
									</span>
								)}
							</div>
							<CaptionPreview
								clipId={firstClipId}
								details={resolvedDetails}
								selection={selection}
								onSelectionChange={setSelection}
							/>
						</div>
					}
				/>

				{/*  TRANSFORM  */}
				<TransformSection
					clipId={firstClipId}
					clip={firstClip}
					onTransformChange={handleTransform}
					onUniformScaleChange={(percent) => {
						if (selection.type !== "caption" && selection.wordIndices.length > 0) {
							handleTransform("scaleX", percent / 100);
							return;
						}
						void dispatchTextCommands(safeClipIds.map((clipId) => ({
							type: "EDIT_TEXT" as const, payload: { clipId, edit: { kind: "uniformScale" as const, percent } },
						})));
					}}
					onPropertyChange={updateProp}
				/>

				{/*  LAYOUT  */}
				<LayoutSection
					details={resolvedDetails}
					onPropertyChange={updateProp}
					selection={selection}
				/>

				{/*  FORMAT  */}
				<FormatSection
					details={resolvedDetails}
					onPropertyChange={updateProp}
				/>

				{/*  COLORS  */}
				<ColorsSection
					details={resolvedDetails}
					onPropertyChange={updateProp}
				/>

				{/*  BACKGROUND  */}
				<BackgroundSection
					details={resolvedDetails}
					onPropertyChange={updateProp}
					wordMode={hasWordSelection}
				/>

				{/*  SPACING  */}
				<SpacingSection
					details={resolvedDetails}
					onPropertyChange={updateProp}
				/>

				{/*  EFFECTS  */}
				<EffectsSection
					details={resolvedDetails}
					onPropertyChange={updateProp}
				/>

			</div>
		</ScrollArea>
	);
}
