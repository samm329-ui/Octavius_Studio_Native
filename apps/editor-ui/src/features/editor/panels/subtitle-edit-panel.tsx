"use client";

import React, { useCallback, useEffect, useState } from "react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useEngineDispatch, useEngineSelector } from "../engine/engine-provider";
import { selectClipsMap } from "../engine/selectors";
import { updateDetails, updateTransform } from "../engine/commands";
import {
	applyEffectMaster,
	normalizeEffectLayers,
	resolvePerWordEffect,
} from "./utils/per-word-effects";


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
	const dispatch = useEngineDispatch();
	const safeClipIds = Array.isArray(clipIds) ? clipIds : (clipIds ? [clipIds] : []);
	const firstClipId = safeClipIds[0] ?? '';
	const clipsMap = useEngineSelector(selectClipsMap);
	const firstClip = firstClipId ? clipsMap[firstClipId] : null;

	// Broadcast helpers: dispatch the same patch to every selected clip id.
	// This keeps multi-edit snappy because the user changes one slider and
	// every clip receives the same value in a single render pass.
	const dispatchToAll = useCallback(
		(patch: Record<string, unknown>) => {
			for (const id of safeClipIds) {
				dispatch(updateDetails(id, patch));
			}
		},
		[dispatch, safeClipIds],
	);
	const dispatchToAllTransform = useCallback(
		(patch: Record<string, unknown>) => {
			for (const id of safeClipIds) {
				dispatch(updateTransform(id, patch));
			}
		},
		[dispatch, safeClipIds],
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

	// Per-word vs global property writes. When the user has selected
	// one or more words, color / weight / decoration / size / position
	// / effect changes apply only to those words (stored in
	// details.wordColors / wordWeights / ...); otherwise the value is
	// global. Also accepts a patch object for linked controls (e.g. Curve
	// slider writes 5 keys atomically) so per-word wordBackgrounds does
	// not suffer the stale-closure lost-update from 5 sequential dispatches.
	const updateProp = useCallback(
		(keyOrPatch: string | Record<string, unknown>, outerValue?: unknown) => {
			const patch: Record<string, unknown> =
				typeof keyOrPatch === "string" ? { [keyOrPatch]: outerValue } : keyOrPatch;
			const keys = Object.keys(patch);
			// Batch path: multiple keys (linked Curve, reset) -> single atomic dispatch
			if (keys.length > 1) {
				const perWordKeys: Record<string, string> = {
					color: "wordColors",
					fontWeight: "wordWeights",
					fontStyle: "wordFontStyles",
					fontFamily: "wordFontFamilies",
					textDecoration: "wordDecorations",
					fontSize: "wordSizes",
					letterSpacing: "wordLetterSpacings",
					wordSpacing: "wordWordSpacings",
					opacity: "wordOpacities",
					textTransform: "wordTextTransforms",
					textAlign: "wordTextAligns",
					textGradient: "wordGradients",
					"transform.x": "wordXs",
					"transform.y": "wordYs",
					"transform.rotate": "wordRotations",
					"transform.scaleX": "wordScales",
					boxBackgroundEnabled: "wordBackgrounds",
					boxColor: "wordBackgrounds",
					boxOpacity: "wordBackgrounds",
					boxPaddingX: "wordBackgrounds",
					boxPaddingY: "wordBackgrounds",
					boxRadius: "wordBackgrounds",
					boxRadiusTL: "wordBackgrounds",
					boxRadiusTR: "wordBackgrounds",
					boxRadiusBL: "wordBackgrounds",
					boxRadiusBR: "wordBackgrounds",
					boxRadiusLinked: "wordBackgrounds",
					boxBlur: "wordBackgrounds",
					boxBorderWidth: "wordBackgrounds",
					boxBorderColor: "wordBackgrounds",
					boxShadow2: "wordBackgrounds",
					boxStyle: "wordBackgrounds",
					boxGradientColorA: "wordBackgrounds",
					boxGradientColorB: "wordBackgrounds",
					boxGradientAngle: "wordBackgrounds",
					boxGradientType: "wordBackgrounds",
				};
				const isPerWord =
					selection.type !== "caption" && selection.wordIndices.length > 0;
				if (isPerWord && keys.some((k) => perWordKeys[k])) {
					const perWordGroups: Record<string, Record<string, unknown>> = {};
					const globalPatch: Record<string, unknown> = {};
					for (const k of keys) {
						const mapKey = perWordKeys[k];
						if (mapKey && isPerWord) {
							if (!perWordGroups[mapKey]) perWordGroups[mapKey] = {};
							perWordGroups[mapKey][k] = patch[k];
						} else {
							globalPatch[k] = patch[k];
						}
					}
					const combined: Record<string, unknown> = { ...globalPatch };
					for (const [mapKey, subPatch] of Object.entries(perWordGroups)) {
						const current = (details[mapKey] as Record<number, unknown>) ?? {};
						const next: Record<number, unknown> = { ...current };
						for (const idx of selection.wordIndices) {
							if (mapKey === "wordBackgrounds") {
								const existing = (next[idx] as Record<string, unknown>) ?? {};
								next[idx] = { ...existing, ...subPatch };
							} else {
								const firstVal = Object.values(subPatch)[0];
								next[idx] = firstVal;
							}
						}
						combined[mapKey] = next;
					}
					dispatchToAll(combined);
					return;
				}
				dispatchToAll(patch);
				return;
			}
			// Single-key fast path (original control flow)
			const key = keys[0];
			const val = patch[key] as unknown;
			const value = val;
			const perWordKeys: Record<string, string> = {
				color: "wordColors",
				fontWeight: "wordWeights",
				fontStyle: "wordFontStyles",
				fontFamily: "wordFontFamilies",
				textDecoration: "wordDecorations",
				fontSize: "wordSizes",
				letterSpacing: "wordLetterSpacings",
				wordSpacing: "wordWordSpacings",
				opacity: "wordOpacities",
				textTransform: "wordTextTransforms",
				textAlign: "wordTextAligns",
				textGradient: "wordGradients",
			// Per-word transform offset (X / Y / rotate).
			"transform.x": "wordXs",
			"transform.y": "wordYs",
			"transform.rotate": "wordRotations",
			"transform.scaleX": "wordScales",
			// Per-word background — stored as `wordBackgrounds` map
			// where each entry holds the full box background config.
			boxBackgroundEnabled: "wordBackgrounds",
			boxColor: "wordBackgrounds",
			boxOpacity: "wordBackgrounds",
			boxPaddingX: "wordBackgrounds",
			boxPaddingY: "wordBackgrounds",
			boxRadius: "wordBackgrounds",
			boxRadiusTL: "wordBackgrounds",
			boxRadiusTR: "wordBackgrounds",
			boxRadiusBL: "wordBackgrounds",
			boxRadiusBR: "wordBackgrounds",
			boxRadiusLinked: "wordBackgrounds",
			boxBlur: "wordBackgrounds",
			boxBorderWidth: "wordBackgrounds",
			boxBorderColor: "wordBackgrounds",
			boxShadow2: "wordBackgrounds",
			boxStyle: "wordBackgrounds",
			boxGradientColorA: "wordBackgrounds",
			boxGradientColorB: "wordBackgrounds",
			boxGradientAngle: "wordBackgrounds",
			boxGradientType: "wordBackgrounds",
			};
			if (
				selection.type !== "caption" &&
				selection.wordIndices.length > 0
			) {
				if (perWordKeys[key]) {
					const mapKey = perWordKeys[key];
					const current =
						(details[mapKey] as Record<number, unknown>) ?? {};
					const next: Record<number, unknown> = { ...current };
					for (const idx of selection.wordIndices) {
						if (mapKey === "wordBackgrounds") {
							const existing = (next[idx] as Record<string, unknown>) ?? {};
							next[idx] = { ...existing, [key]: value };
						} else {
							next[idx] = value;
						}
					}
					dispatchToAll({ [mapKey]: next });
					return;
				}
			if (key === "effects" && value && typeof value === "object") {
				const effectsPatch = value as Record<string, unknown>;
				const updates: Record<string, unknown> = {};
				if (effectsPatch.shadow !== undefined) {
					const current =
						(details.wordShadows as Record<number, unknown>) ?? {};
					const next: Record<number, unknown> = { ...current };
					const effectValue = applyEffectMaster(
						normalizeEffectLayers(effectsPatch.shadow),
						(effectsPatch.shadow as any)?.enabled !== false,
					);
					for (const idx of selection.wordIndices) {
						next[idx] = effectValue;
					}
					updates.wordShadows = next;
				}
				if (effectsPatch.glow !== undefined) {
					const current =
						(details.wordGlows as Record<number, unknown>) ?? {};
					const next: Record<number, unknown> = { ...current };
					const effectValue = applyEffectMaster(
						normalizeEffectLayers(effectsPatch.glow),
						(effectsPatch.glow as any)?.enabled !== false,
					);
					for (const idx of selection.wordIndices) {
						next[idx] = effectValue;
					}
					updates.wordGlows = next;
				}
				if (effectsPatch.stroke !== undefined) {
					const current =
						(details.wordStrokes as Record<number, unknown>) ?? {};
					const next: Record<number, unknown> = { ...current };
					const effectValue = applyEffectMaster(
						normalizeEffectLayers(effectsPatch.stroke),
						(effectsPatch.stroke as any)?.enabled !== false,
					);
					for (const idx of selection.wordIndices) {
						next[idx] = effectValue;
					}
					updates.wordStrokes = next;
				}
				if (effectsPatch.outline !== undefined) {
					const current =
						(details.wordOutlines as Record<number, unknown>) ?? {};
					const next: Record<number, unknown> = { ...current };
					const effectValue = applyEffectMaster(
						normalizeEffectLayers(effectsPatch.outline),
						(effectsPatch.outline as any)?.enabled !== false,
					);
					for (const idx of selection.wordIndices) {
						next[idx] = effectValue;
					}
					updates.wordOutlines = next;
				}
				if (Object.keys(updates).length > 0) {
					dispatchToAll(updates);
					return;
				}
			}
			}
			// For global effects, merge into existing effects object
			if (key === "effects" && value && typeof value === "object") {
				const merged = { ...(details.effects ?? {}), ...(value as Record<string, unknown>) };
				dispatchToAll({ effects: merged });
				return;
			}
			dispatchToAll({ [key]: value });
		},
		[dispatch, safeClipIds, selection, details],
	);

	const handleTransform = useCallback(
		(property: string, value: number) => {
			// If a word is selected, route X / Y / rotate / scale into
			// the per-word maps so the renderer applies the offset only
			// to that word.
			const wordTransformMap: Record<string, string> = {
				x: "wordXs",
				y: "wordYs",
				rotate: "wordRotations",
				scaleX: "wordScales",
			};
			if (
				selection.type !== "caption" &&
				selection.wordIndices.length > 0 &&
				wordTransformMap[property]
			) {
				const mapKey = wordTransformMap[property];
				const current =
					(details[mapKey] as Record<number, number>) ?? {};
				const next: Record<number, number> = { ...current };
				for (const idx of selection.wordIndices) {
					next[idx] = value;
				}
				dispatchToAll({ [mapKey]: next });
				return;
			}
			dispatchToAllTransform({ [property]: value });
		},
		[dispatch, safeClipIds, selection, details],
	);

	const handleOpacity = useCallback(
		(value: number) => {
			const normalized = Math.min(1, Math.max(0, value / 100));
			dispatchToAllTransform({ opacity: normalized });
		},
		[dispatch, safeClipIds],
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
		<ScrollArea className="flex-1 overflow-y-auto overflow-x-hidden no-scrollbar">
			<div className="flex flex-col gap-1 py-1">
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
