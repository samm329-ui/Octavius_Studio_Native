"use client";

import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { calculateTextStyles, resolveStrokePaintLayers, resolveSharedTextStyle } from "../player/styles";
import { normalizeEffectLayers } from "./utils/per-word-effects";
import { ensureTextFaces } from "../utils/fonts";
import { deriveEffectiveWords } from "./utils/caption-text";
import {
	breakWordsIntoRows,
	justifyContentForAlign,
	resolveLineAlignment,
} from "../render/shared/caption-layout";
import {
	buildCaptionBoxStyle,
	applyOpacityToColor,
	resolveCanonicalBoxPadding,
	resolvePerWordBoxPadding,
} from "../render/shared/caption-box-style";

interface WordData {
	word: string;
	start: number;
	end: number;
	is_power?: boolean;
	is_keyword?: boolean;
	spacesBefore?: number;
}

export interface Selection {
	type: "caption" | "line" | "word" | "multi-word";
	wordIndices: number[];
	lineIndex?: number;
}

interface CaptionPreviewProps {
	clipId: string;
	details: Record<string, any>;
	selection: Selection;
	onSelectionChange: (selection: Selection) => void;
}

// TXT-003: colour-opacity folding uses the single shared helper
// (applyOpacityToColor in render/shared/caption-box-style.ts) so this
// preview folds rgba()/8-digit-hex alphas exactly like the player and the
// Rust renderer, instead of silently ignoring opacity for those formats.

export default function CaptionPreview({
	details,
	selection,
	onSelectionChange,
}: CaptionPreviewProps) {
	const containerRef = useRef<HTMLDivElement>(null);
	const textRef = useRef<HTMLDivElement>(null);
	const [containerWidth, setContainerWidth] = useState(0);

	const text = (details.text as string) ?? "";
	const words = (details.words as WordData[]) ?? [];
	const lineBreaks = (details.lineBreaks as number[]) ?? [];
	const captionContainerWidth = (details.width as number) ?? 800;
	// TXT-042: shared canonical resolution (fontSize fallback 64 owned there).
	const sharedStyle = resolveSharedTextStyle(details);
	const fontSize = sharedStyle.fontSize;
	const lineHeightStr = String(details.lineHeight ?? "1.2");
	const lineHeight =
		lineHeightStr === "normal"
			? 1.2
			: Number.parseFloat(lineHeightStr) || 1.2;
	const wordSpacingPx =
		parseFloat(String(details.wordSpacing ?? "0")) || 0;

	useEffect(() => {
		if (!containerRef.current) return;
		const observer = new ResizeObserver((entries) => {
			for (const entry of entries) {
				setContainerWidth(entry.contentRect.width);
			}
		});
		observer.observe(containerRef.current);
		return () => observer.disconnect();
	}, []);

	// This DOM canvas uses CSS font descriptors, not explicit font files.
	// Make sure the exact requested weight/italic face is registered before
	// the first paint; otherwise the browser synthesizes a face that does not
	// match the native renderer.
	useEffect(() => {
		void ensureTextFaces(details);
	}, [
		details.fontFamily,
		details.fontWeight,
		details.fontStyle,
		details.wordFontFamilies,
		details.wordWeights,
		details.wordFontStyles,
	]);

	// Preview scale: keep Y consistent between single-word and multi-word.
	// Use a fixed 800px reference so "Caption" (default, no words) and
	// "Caption " (with trailing space, now words.length>0) share the same
	// scale and Y-padding. Do not use details.width which is small for
	// single-word auto-captions and made scale=1 → Y too tall.
	const PREVIEW_CAPTION_WIDTH = 800;
	const scale = containerWidth === 0 ? 1 : Math.min(1, containerWidth / PREVIEW_CAPTION_WIDTH);
	const scaledFontSize = Math.round(fontSize * scale);
	const scaledLineHeight = Math.round(scaledFontSize * lineHeight);

	const textStyle = calculateTextStyles(details, true);

	const perWordColors =
		(details.wordColors as Record<number, string> | undefined) ?? {};
	const perWordWeights =
		(details.wordWeights as Record<number, string> | undefined) ?? {};
	const perWordSizes =
		(details.wordSizes as Record<number, number> | undefined) ?? {};
	const perWordRotations =
		(details.wordRotations as Record<number, number> | undefined) ?? {};
	const perWordFontStyles =
		(details.wordFontStyles as Record<number, string> | undefined) ?? {};
	const perWordTextTransforms =
		(details.wordTextTransforms as Record<number, string> | undefined) ?? {};
	const perWordDecorations =
		(details.wordDecorations as Record<number, string> | undefined) ?? {};
	const perWordFontFamilies =
		(details.wordFontFamilies as Record<number, string> | undefined) ?? {};
	const perWordLetterSpacings =
		(details.wordLetterSpacings as Record<number, string> | undefined) ?? {};
	const perWordOpacities =
		(details.wordOpacities as Record<number, number> | undefined) ?? {};
	const perWordShadows =
		(details.wordShadows as Record<number, any> | undefined) ?? {};
	const perWordGlows =
		(details.wordGlows as Record<number, any> | undefined) ?? {};
	const perWordStrokes =
		(details.wordStrokes as Record<number, any> | undefined) ?? {};
	const perWordOutlines =
		(details.wordOutlines as Record<number, any> | undefined) ?? {};
	const perWordGradients =
		(details.wordGradients as Record<number, any> | undefined) ?? {};
	const perWordBackgrounds =
		(details.wordBackgrounds as Record<number, Record<string, any>> | undefined) ?? {};

	const hasPerWordGradients = Object.keys(perWordGradients).length > 0;
	const effectiveTextStyle = (() => {
		let s: Record<string, unknown> = { ...textStyle } as Record<string, unknown>;
		if (hasPerWordGradients) {
			s.backgroundImage = undefined;
			s.backgroundClip = undefined;
			s.WebkitBackgroundClip = undefined;
			s.WebkitTextFillColor = undefined;
		}
		return s as typeof textStyle;
	})();

	// Refault: a freshly added caption has text:"Caption" but no words array.
	// The fallback branch (max-width:600, display:block) was visually different
	// from the wordRows branch (max-width:100%, display:flex) — so single-word
	// looked "long in Y, left-shifted, radius 2" while adding a space (which
	// populated words) switched to the correct flex path. Unify by deriving a
	// single synthetic word from text when words is empty.
	// TXT-044: empty words[] derives ALL tokens (with authored breaks)
	// from text via the shared retokenizer — never the first token only.
	const derivedWords = deriveEffectiveWords(text, words);
	const effectiveWords = words.length > 0 ? words : derivedWords.words;
	const effectiveLineBreaks = lineBreaks.length > 0 ? lineBreaks : derivedWords.lineBreaks;
	// TXT-043: rows are broken at the caption BOX width (shared
	// breaker), never at panel width. The canvas measurer uses the
	// scaled font + per-word span padding so greedy decisions match
	// the rendered advances; overflow beyond the panel is handled by
	// the existing fitScale shrink, not by re-breaking.
	const measureCanvasRef = useRef<CanvasRenderingContext2D | null>(null);
	const wordRows: { words: WordData[]; startIndex: number }[] = (() => {
		const boxWidthPx = Math.max(1, (Number(details.width) || 600) * scale);
		const padXPx = Math.max(2, Math.round(2 * scale));
		const measurer = (t: string, word?: { spacesBefore?: number }): number => {
			try {
				if (!measureCanvasRef.current) {
					measureCanvasRef.current = document
						.createElement("canvas")
						.getContext("2d");
				}
				const ctx = measureCanvasRef.current;
				if (!ctx) return t.length * scaledFontSize * 0.5 + 2 * padXPx;
				ctx.font = `${sharedStyle.fontStyle} ${sharedStyle.fontWeight} ${scaledFontSize}px ${sharedStyle.fontFamily}`;
				const extra =
					word?.spacesBefore && word.spacesBefore > 1
						? (word.spacesBefore - 1) * ctx.measureText(" ").width
						: 0;
				return ctx.measureText(t).width + 2 * padXPx + extra;
			} catch {
				return t.length * scaledFontSize * 0.5 + 2 * padXPx;
			}
		};
		return breakWordsIntoRows(effectiveWords, effectiveLineBreaks, boxWidthPx, measurer);
	})();

	const findWordIndex = (target: EventTarget | null): number | null => {
		if (!target || !(target as HTMLElement).closest) return null;
		const el = (target as HTMLElement).closest("[data-word-index]");
		if (!el) return null;
		const idx = Number((el as HTMLElement).dataset.wordIndex);
		return Number.isNaN(idx) ? null : idx;
	};

	const handleTextClick = useCallback(
		(e: React.MouseEvent) => {
			const lineGutter = (e.target as HTMLElement).closest<HTMLElement>("[data-line-index]");
			if (lineGutter) {
				const rowIdx = Number(lineGutter.dataset.lineIndex);
				if (!Number.isNaN(rowIdx)) {
					const rowWordIndices = wordRows[rowIdx]
						? wordRows[rowIdx].words.map((_, i) => wordRows[rowIdx].startIndex + i)
						: [];
					if (rowWordIndices.length > 0) {
						onSelectionChange({
							type: "line",
							wordIndices: rowWordIndices,
							lineIndex: rowIdx,
						});
					}
				}
				return;
			}
			const wordIdx = findWordIndex(e.target);
			if (wordIdx !== null) {
				if (e.shiftKey) {
					const has = selection.wordIndices.includes(wordIdx);
					const next = has
						? selection.wordIndices.filter((i) => i !== wordIdx)
						: [...selection.wordIndices, wordIdx].sort((a, b) => a - b);
					if (next.length === 0) {
						onSelectionChange({ type: "caption", wordIndices: [] });
						return;
					}
					onSelectionChange({
						type: next.length > 1 ? "multi-word" : "word",
						wordIndices: next,
					});
				} else {
					onSelectionChange({
						type: "word",
						wordIndices: [wordIdx],
					});
				}
			} else {
				onSelectionChange({ type: "caption", wordIndices: [] });
			}
		},
		[selection.wordIndices, onSelectionChange, wordRows],
	);

	const useBoxBackground = Boolean(details.boxBackgroundEnabled);
	const boxColor = (details.boxColor as string) ?? "#000000";
	// Defaults MUST mirror the Rust export builder (the authority):
	// boxOpacity defaults to 0.8 there (text_render_ir builder.rs), and the
	// player styles already use 0.8. The mini preview previously defaulted
	// to 1.0, rendering the same clip more opaque here than in export.
	const boxOpacity =
		details.boxOpacity !== undefined ? Number(details.boxOpacity) : 0.8;
	// TXT-016 (D4): canonical chain shared with the player resolver.
	const { padX: boxPadX, padY: boxPadY } = resolveCanonicalBoxPadding(details);
	const boxRadius = (details.boxRadius as number) ?? 8;
	const boxRadiusTL = (details.boxRadiusTL as number) ?? boxRadius;
	const boxRadiusTR = (details.boxRadiusTR as number) ?? boxRadius;
	const boxRadiusBL = (details.boxRadiusBL as number) ?? boxRadius;
	const boxRadiusBR = (details.boxRadiusBR as number) ?? boxRadius;
	const boxBorderWidth = (details.boxBorderWidth as number) ?? 0;
	const boxBorderColor = (details.boxBorderColor as string) ?? "#ffffff";
	const boxFillType = (details.boxStyle as string) ?? "solid";
	const boxGradientColorA = (details.boxGradientColorA as string) ?? "#ffffff";
	const boxGradientColorB = (details.boxGradientColorB as string) ?? "#B7A9E8";
	const boxGradientAngle = (details.boxGradientAngle as number) ?? 90;
	const boxGradientType = (details.boxGradientType as string) ?? "linear";
	const boxShadow = details.boxShadow2 as
		| { enabled?: boolean; color?: string; x?: number; y?: number; blur?: number; opacity?: number }
		| undefined;

	const boxStyle: React.CSSProperties | undefined = buildCaptionBoxStyle({
		enabled: useBoxBackground,
		fillType: boxFillType as "solid" | "gradient" | "glass",
		solidColor: boxColor,
		solidOpacity: boxOpacity,
		gradientColorA: boxGradientColorA,
		gradientColorB: boxGradientColorB,
		gradientAngle: boxGradientAngle,
		gradientType: boxGradientType as "linear" | "radial",
		padX: boxPadX,
		padY: boxPadY,
		radiusTL: boxRadiusTL,
		radiusTR: boxRadiusTR,
		radiusBR: boxRadiusBR,
		radiusBL: boxRadiusBL,
		borderWidth: boxBorderWidth,
		borderColor: boxBorderColor,
		shadow: boxShadow,
		scale,
	}) as React.CSSProperties | undefined;

	// Line-level modes paint per-row pills in the player renderer and the
	// container carries NO background/padding there
	// (caption-word-renderer.tsx LINE_LEVEL_MODES). Spreading the full box
	// style unconditionally stacked container + pill padding and was the main
	// source of the mini preview's inflated Y padding.
	const behaviorMode = (details.wordBehavior as { mode?: string } | undefined)?.mode ?? "plain";
	const isLineLevelMode = behaviorMode === "stackedLines" || behaviorMode === "doubleLine";
	const containerBoxStyle: React.CSSProperties | undefined = isLineLevelMode
		? ({
				borderRadius: boxStyle?.borderRadius,
				boxShadow: boxStyle?.boxShadow,
			} as React.CSSProperties)
		: boxStyle;

	const buildWordTextShadow = (wordIndex: number): string | undefined => {
		const shadows: string[] = [];
		const wordShadow = perWordShadows[wordIndex];
		const wordGlow = perWordGlows[wordIndex];
		const hasPerWordEffect = wordShadow !== undefined || wordGlow !== undefined;

		if (wordShadow) {
			const layers = normalizeEffectLayers(wordShadow);
			for (const l of layers) {
				if (l?.enabled === false) continue;
				const color = applyOpacityToColor(l?.color ?? "#000000", l?.opacity ?? 0.5);
				shadows.push(`${l?.x ?? 0}px ${l?.y ?? 0}px ${l?.blur ?? 0}px ${color}`);
			}
		}
		if (wordGlow) {
			const layers = normalizeEffectLayers(wordGlow);
			for (const l of layers) {
				if (l?.enabled === false) continue;
				const intensity = l?.intensity ?? 1;
				const radius = l?.blur ?? 18;
				const spread = l?.spread ?? 0;
				const color = applyOpacityToColor(l?.color ?? "#FFFFFF", l?.opacity ?? 1);
				// Same clamp + spread + ×0.4 stack as the player renderer.
				const r = Math.min(radius, 14) * intensity + spread;
				shadows.push(
					`0 0 ${r}px ${color}, 0 0 ${r * 0.4}px ${color}`,
				);
			}
		}
		if (!hasPerWordEffect) {
			const effects = details.effects as any;
			if (effects?.shadow?.enabled) {
				for (const l of effects.shadow.layers ?? []) {
					if (l.enabled === false) continue;
					const color = applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 0.5);
					shadows.push(`${l.x ?? 0}px ${l.y ?? 0}px ${l.blur ?? 0}px ${color}`);
				}
			}
			if (effects?.glow?.enabled) {
				for (const l of effects.glow.layers ?? []) {
					if (l.enabled === false) continue;
					const intensity = l.intensity ?? 1;
					const r =
						Math.min(l.blur ?? 18, 14) * intensity + (l.spread ?? 0);
					const color = applyOpacityToColor(l.color ?? "#FFFFFF", l.opacity ?? 1);
					shadows.push(
						`0 0 ${r}px ${color}, 0 0 ${r * 0.4}px ${color}`,
					);
				}
			}
		}
		return shadows.length > 0 ? shadows.join(", ") : undefined;
	};

	const buildWordStroke = (wordIndex: number): { width: number; color: string } | undefined => {
		const wordStroke = perWordStrokes[wordIndex];
		if (wordStroke) {
			const layers = normalizeEffectLayers(wordStroke);
			for (const l of layers) {
				if (l?.enabled === false) continue;
				return { width: l?.width ?? 2, color: applyOpacityToColor(l?.color ?? "#000000", l?.opacity ?? 1) };
			}
		}
		const effects = details.effects as any;
		if (effects?.stroke?.enabled) {
			for (const l of effects.stroke.layers ?? []) {
				if (l.enabled === false) continue;
				return { width: l.width ?? 2, color: applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 1) };
			}
		}
		return undefined;
	};

	// TXT-032D (approved D1/D2): ALL eligible stroke layers for layered
	// rendering, width-descending (stable tie = authored order). Per-word
	// overrides replace the clip-level set entirely (existing precedence);
	// clip-level set includes a genuine border stroke (shared resolver).
	// Single-layer results keep the legacy single-slot render path.
	const buildWordStrokeLayers = (
		wordIndex: number,
	): { width: number; color: string }[] => {
		const wordStroke = perWordStrokes[wordIndex];
		if (wordStroke) {
			const layers = normalizeEffectLayers(wordStroke)
				.filter((l: any) => l?.enabled !== false && Number(l?.width ?? 0) > 0)
				.map((l: any) => ({
					width: Number(l.width ?? 2),
					color: applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 1),
				}));
			if (layers.length > 0) {
				return layers.sort((a, b) => b.width - a.width);
			}
		}
		return resolveStrokePaintLayers(details as any);
	};

	const buildWordOutline = (wordIndex: number): { width: number; color: string } | undefined => {
		const wordOutline = perWordOutlines[wordIndex];
		if (wordOutline) {
			const layers = normalizeEffectLayers(wordOutline);
			for (const l of layers) {
				if (l?.enabled === false) continue;
				return { width: l?.width ?? 2, color: applyOpacityToColor(l?.color ?? "#000000", l?.opacity ?? 1) };
			}
		}
		const effects = details.effects as any;
		if (effects?.outline?.enabled) {
			for (const l of effects.outline.layers ?? []) {
				if (l.enabled === false) continue;
				return { width: l.width ?? 2, color: applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 1) };
			}
		}
		return undefined;
	};

	const isCaptionSelected = selection.type === "caption" && selection.wordIndices.length === 0;

	// Box-aware height: use effectiveWords so single-word "Caption" (words=[]
	// but text="Caption") is treated as 1 word, not 0. The fallback vs
	// wordRows split made single-word Y look "too long" because the fallback's
	// 600px max-width and block display gave a different box height than the
	// flex wordRows path. Unifying via effectiveWords keeps Y identical for
	// "Caption" and "Caption " (2 words) and matches the main preview.
	const roundedPadYForHeight = useBoxBackground
		? (scale === 1 ? boxPadY : Math.max(1, Math.round(boxPadY * scale)))
		: 0;
	const roundedBorderForHeight = useBoxBackground ? boxBorderWidth : 0;
	const isLineLevel = (details.wordBehavior as { mode?: string } | undefined)?.mode === "stackedLines" || (details.wordBehavior as { mode?: string } | undefined)?.mode === "doubleLine";
	const wordsForHeight = effectiveWords.length === 0 ? 1 : effectiveWords.length;
	const estimatedRowsForHeight = Math.max(
		1,
		Math.ceil(wordsForHeight / Math.max(1, Math.floor(800 / Math.max(1, scaledFontSize * 5)))),
	);
	const contentNeededHeight =
		estimatedRowsForHeight * scaledLineHeight +
		(isLineLevel ? 0 : 2 * roundedPadYForHeight + 2 * roundedBorderForHeight) +
		24; // outer 12px padding each side
	const panelMinHeight = Math.max(120, Math.min(200, contentNeededHeight));

	// Fit-to-panel zoom for width overflow: single-word captions with small
	// details.width keep scale=1, so a large word + box can exceed panel
	// width. Measure and uniformly scale down only when needed. Height is
	// now handled by the panel growing via flex (no absolute overlay), so
	// Y-overflow is fixed by allowing growth, not by scaling.
	const [fitScale, setFitScale] = useState(1);
	useLayoutEffect(() => {
		const el = textRef.current;
		const container = containerRef.current;
		if (!el || !container) return;
		const measure = () => {
			const availW = container.clientWidth - 24;
			if (availW <= 0) return;
			let maxWordW = 0;
			el.querySelectorAll<HTMLElement>("[data-word-index]").forEach((s) => {
				maxWordW = Math.max(maxWordW, s.offsetWidth);
			});
			const neededW = Math.max(el.scrollWidth, maxWordW + 16);
			if (neededW <= 0) return;
			const s = Math.min(1, availW / neededW);
			setFitScale((prev) => (Math.abs(prev - s) > 0.001 ? s : prev));
		};
		measure();
		const ro = new ResizeObserver(measure);
		ro.observe(el);
		ro.observe(container);
		if (typeof document !== "undefined" && "fonts" in document) {
			document.fonts.ready.then(measure).catch(() => {});
		}
		return () => ro.disconnect();
	}, [effectiveWords, details, scaledFontSize, scaledLineHeight, containerWidth, useBoxBackground, boxPadX, boxPadY, boxBorderWidth]);

		return (
		<div
			ref={containerRef}
			className="relative w-full rounded flex items-center justify-center"
			style={{
				minHeight: panelMinHeight,
				padding: "12px",
				backgroundColor: "#171a21",
			}}
			tabIndex={0}
			onKeyDown={(e) => {
				if (e.key === "Escape") {
					onSelectionChange({ type: "caption", wordIndices: [] });
				}
			}}
		>
				{effectiveWords.length > 0 ? (
				<div
					ref={textRef}
					onClick={handleTextClick}
					style={{
						...effectiveTextStyle,
						...containerBoxStyle,
						fontSize: scaledFontSize,
						lineHeight: scaledLineHeight,
						textAlign: effectiveTextStyle.textAlign as any,
						// The shared text styles carry an UNSCALED max-width
						// (600px) from calculateTextStyles — inside the narrow
						// panel that pushed the boxed caption outside the
						// preview viewport. Constrain to the panel width.
						maxWidth: "100%",
						overflowWrap: "break-word",
						pointerEvents: "auto",
						userSelect: "none",
						display: "flex",
						flexDirection: "column",
						gap: 0,
						outline: isCaptionSelected ? "2px solid #4ea1ff" : undefined,
						borderRadius: isCaptionSelected ? "6px" : undefined,
						alignItems:
							effectiveTextStyle.textAlign === "center"
								? "center"
								: effectiveTextStyle.textAlign === "right"
									? "flex-end"
									: "flex-start",
						// Zoom-to-fit: uniformly shrink the whole rendered block
						// (font, box padding, stroke/outline, gutter) so a large
						// single-word caption with a background box / outline
						// stays fully visible inside the panel. transformOrigin
						// center keeps the block centered while shrinking.
						transform: fitScale < 1 ? `scale(${fitScale})` : undefined,
						transformOrigin: "center center",
					}}
					>
						{wordRows.map((row, rowIdx) => {
							const rowWordIndices = row.words.map(
								(_, i) => row.startIndex + i,
							);
							return (
								<div
									key={rowIdx}
									style={{
										display: "flex",
										flexDirection: "row",
										flexWrap: "nowrap",
										alignItems: "center",
										gap: wordSpacingPx > 0 ? "0px" : "2px",
										justifyContent: justifyContentForAlign(
											resolveLineAlignment(details, rowWordIndices).align,
										),
										width: "100%",
										position: "relative",
									}}
								>
									<button
										type="button"
										data-line-index={rowIdx}
										aria-label={`Select line ${rowIdx + 1}`}
										className="cursor-pointer bg-transparent border-l-2 border-transparent hover:border-white/20"
										style={{
											position: "absolute",
											left: "-20px",
											top: 0,
											bottom: 0,
											width: "16px",
											padding: "0 4px",
										}}
									/>
									{row.words.map((w, i) => {
										const wordIndex = row.startIndex + i;
										const isSelected = selection.wordIndices.includes(wordIndex);
										const isLastInRow = i === row.words.length - 1;

										const wordTextShadow = buildWordTextShadow(wordIndex);
										const wordStroke = buildWordStroke(wordIndex);
										const wordOutline = buildWordOutline(wordIndex);

									// Resolve gradient for this word
									const perWordGrad = perWordGradients[wordIndex];
									const globalGrad = details.textGradient as
										| { enabled?: boolean; type?: string; colorA?: string; colorB?: string; angle?: number; gradient?: string }
										| undefined;
									const resolvedGrad = perWordGrad ?? (globalGrad?.enabled ? globalGrad : undefined);
									const gradientBg =
										resolvedGrad?.gradient ||
										(resolvedGrad?.type === "radial"
											? `radial-gradient(circle, ${resolvedGrad.colorA || "#ffffff"}, ${resolvedGrad.colorB || "#B7A9E8"})`
											: `linear-gradient(${resolvedGrad?.angle ?? 90}deg, ${resolvedGrad?.colorA || "#ffffff"}, ${resolvedGrad?.colorB || "#B7A9E8"})`);

									const wordStyle: React.CSSProperties = {
										display: "inline-block",
										flex: "0 0 auto",
										lineHeight: "normal",
										color: resolvedGrad ? "transparent" : (perWordColors[wordIndex] ?? sharedStyle.color),
										fontWeight: perWordWeights[wordIndex] ?? undefined,
										fontStyle: perWordFontStyles[wordIndex] ?? undefined,
										textDecoration: perWordDecorations[wordIndex] ?? undefined,
										textTransform: perWordTextTransforms[wordIndex] ?? undefined,
										fontFamily: perWordFontFamilies[wordIndex] ?? undefined,
											letterSpacing: perWordLetterSpacings[wordIndex] ?? undefined,
											opacity: perWordOpacities[wordIndex] ?? undefined,
											fontSize: perWordSizes[wordIndex]
												? `${perWordSizes[wordIndex] * scale}px`
												: undefined,
											transform: perWordRotations[wordIndex]
												? `rotate(${perWordRotations[wordIndex]}deg)`
												: undefined,
											textShadow: wordTextShadow,
											WebkitTextStroke: wordStroke
												? `${wordStroke.width * scale}px ${wordStroke.color}`
												: undefined,
											paintOrder: wordStroke ? ("stroke fill" as any) : undefined,
									padding: `${Math.max(1, Math.round(1 * scale))}px ${Math.max(2, Math.round(2 * scale))}px`,
									border: isSelected ? "1px solid #4ea1ff" : "1px solid transparent",
									borderRadius: "4px",
											cursor: "pointer",
											...(() => {
									const wbg = perWordBackgrounds[wordIndex];
											if (wbg?.boxBackgroundEnabled) {
													const wFillType = (wbg.boxStyle as string) ?? "solid";
													const c = wbg.boxColor ?? "#000000";
													// Rust per-word box default is also 0.8 (builder.rs).
													const o = wbg.boxOpacity ?? 0.8;
													const bs = wbg.boxShadow2;
													const bsCss = bs?.enabled
														? `${bs.x ?? 0}px ${bs.y ?? 0}px ${bs.blur ?? 0}px ${bs.color ?? "#000000"}`
														: undefined;
													const wGradBg = wFillType === "gradient"
														? wbg.boxGradientType === "radial"
															? `radial-gradient(circle, ${wbg.boxGradientColorA ?? "#ffffff"}, ${wbg.boxGradientColorB ?? "#B7A9E8"})`
															: `linear-gradient(${wbg.boxGradientAngle ?? 90}deg, ${wbg.boxGradientColorA ?? "#ffffff"}, ${wbg.boxGradientColorB ?? "#B7A9E8"})`
														: undefined;
													return {
														backgroundColor: wFillType === "glass"
															? `rgba(255, 255, 255, ${o * 0.15})`
															: wFillType === "gradient"
																? undefined
																: applyOpacityToColor(c, o),
														backgroundImage: wGradBg,
														// TXT-016 (D4): per-word pill padding (C) — own entry only, defaults (8,4).
													padding: `${resolvePerWordBoxPadding(wbg).padY * scale}px ${resolvePerWordBoxPadding(wbg).padX * scale}px`,
														borderRadius: `${(wbg.boxRadiusTL ?? wbg.boxRadius ?? 4) * scale}px ${(wbg.boxRadiusTR ?? wbg.boxRadius ?? 4) * scale}px ${(wbg.boxRadiusBR ?? wbg.boxRadius ?? 4) * scale}px ${(wbg.boxRadiusBL ?? wbg.boxRadius ?? 4) * scale}px`,
														border: wbg.boxBorderWidth > 0
															? `${wbg.boxBorderWidth}px solid ${wbg.boxBorderColor ?? "#ffffff"}`
															: undefined,
														boxShadow: bsCss,
													};
												}
												return {};
											})(),
											backgroundImage: resolvedGrad ? gradientBg : undefined,
											backgroundClip: resolvedGrad ? "text" : undefined,
											WebkitBackgroundClip: resolvedGrad ? "text" : undefined,
										};

										// TXT-032D: >1 eligible stroke layers render as stacked
										// copies (widest first, transparent fill) under the fill
										// copy, inside one grid wrapper that carries selection,
										// transform and animation state. Copies are inert
										// (aria-hidden, pointer-events none). Single-layer and
										// no-stroke words keep the legacy single-element path.
										const strokeLayers = buildWordStrokeLayers(wordIndex);
										const multiStroke = strokeLayers.length > 1;
										const handleWordClick = (e: React.MouseEvent) => {
											e.stopPropagation();
											const has = selection.wordIndices.includes(wordIndex);
											if (e.shiftKey) {
												const next = has
													? selection.wordIndices.filter((i) => i !== wordIndex)
													: [...selection.wordIndices, wordIndex].sort((a, b) => a - b);
												if (next.length === 0) onSelectionChange({ type: "caption", wordIndices: [] });
												else onSelectionChange({ type: next.length > 1 ? "multi-word" : "word", wordIndices: next });
											} else {
												onSelectionChange({ type: "word", wordIndices: [wordIndex] });
											}
										};
										const renderLayeredWord = (opts: {
											key?: number;
											withHandlers?: boolean;
											withData?: boolean;
										}) => {
											const fillRest = { ...(wordStyle as Record<string, any>) };
											const stackedTextShadow = fillRest.textShadow;
											const wordBorder = fillRest.border;
											const wordBorderRadius = fillRest.borderRadius;
											const wordTransform = fillRest.transform;
											const wordOpacity = fillRest.opacity;
											delete fillRest.WebkitTextStroke;
											delete fillRest.paintOrder;
											delete fillRest.border;
											delete fillRest.borderRadius;
											delete fillRest.transform;
											delete fillRest.opacity;
											delete fillRest.display;
											delete fillRest.flex;
											delete fillRest.cursor;
											delete fillRest.textShadow;
											const copyTextStyle: React.CSSProperties = {
												gridArea: "1 / 1",
												fontFamily: wordStyle.fontFamily,
												fontWeight: wordStyle.fontWeight,
												fontStyle: wordStyle.fontStyle,
												fontSize: wordStyle.fontSize,
												letterSpacing: wordStyle.letterSpacing,
												lineHeight: wordStyle.lineHeight,
												textTransform: wordStyle.textTransform,
												padding: wordStyle.padding,
												pointerEvents: "none",
											};
											return (
												<span
													key={opts.key}
													data-word-index={opts.withData ? wordIndex : undefined}
													data-row-index={opts.withData ? rowIdx : undefined}
													onClick={opts.withHandlers ? handleWordClick : undefined}
													style={{
														display: "grid",
														position: "relative",
														flex: "0 0 auto",
														border: wordBorder,
														borderRadius: wordBorderRadius,
														transform: wordTransform,
														opacity: wordOpacity,
														cursor: "pointer",
														pointerEvents: "auto",
														// TXT-032D: wrapper/fill must not inherit the container's
														// single-slot stroke (calculateTextStyles first-eligible).
														WebkitTextStroke: "0px transparent",
													} as React.CSSProperties}
												>
													{stackedTextShadow ? (
														<span
															aria-hidden="true"
															style={{ ...copyTextStyle, color: "transparent", WebkitTextStroke: "0px transparent", textShadow: stackedTextShadow }}
														>
															{w.word}
														</span>
													) : null}
													{strokeLayers.map((l, li) => (
														<span
															key={li}
															aria-hidden="true"
															style={{
																...copyTextStyle,
																color: "transparent",
																WebkitTextStroke: `${l.width * scale}px ${l.color}`,
																paintOrder: "stroke fill",
															}}
														>
															{w.word}
														</span>
													))}
													<span style={{ ...fillRest, gridArea: "1 / 1", WebkitTextStroke: "0px transparent" }}>{w.word}</span>
												</span>
											);
										};

										if (wordOutline) {
											const outlineStyle: React.CSSProperties = {
												WebkitTextStroke: `${wordOutline.width * scale}px ${wordOutline.color}`,
												paintOrder: "stroke fill",
												color: "transparent",
											};
											return (
												<span
													key={wordIndex}
													data-word-index={wordIndex}
													data-row-index={rowIdx}
													onClick={handleWordClick}
													style={{ ...outlineStyle, cursor: "pointer", pointerEvents: "auto" }}
												>
													{multiStroke ? (
														renderLayeredWord({ withData: true })
													) : (
														<span
															data-word-index={wordIndex}
															data-row-index={rowIdx}
															style={{ ...wordStyle, pointerEvents: "auto" }}
														>
															{w.word}
														</span>
													)}
												</span>
											);
										}

										if (multiStroke) {
											return renderLayeredWord({ key: wordIndex, withHandlers: true, withData: true });
										}

										return (
											<span
												key={wordIndex}
												data-word-index={wordIndex}
												data-row-index={rowIdx}
												onClick={handleWordClick}
												style={{ ...wordStyle, cursor: "pointer", pointerEvents: "auto" }}
											>
												{w.word}
											</span>
										);
									})}
								</div>
							);
						})}
					</div>
				) : (
					<div
						style={{
							...effectiveTextStyle,
							...containerBoxStyle,
							fontSize: scaledFontSize,
							lineHeight: scaledLineHeight,
							maxWidth: "100%",
							overflowWrap: "break-word",
							display: "flex",
							flexDirection: "column",
							gap: 0,
							alignItems:
								(effectiveTextStyle.textAlign ?? "center") === "center"
									? "center"
									: (effectiveTextStyle.textAlign ?? "center") === "right"
										? "flex-end"
										: "flex-start",
							transform: fitScale < 1 ? `scale(${fitScale})` : undefined,
							transformOrigin: "center center",
						}}
						className="text-zinc-400"
					>
						{text || "Caption preview"}
					</div>
				)}
		</div>
	);
}
