import type { CaptionTemplate, ActiveTypography } from "./caption-template-types";
import { updateDetails } from "../engine/commands";
import { engineStore } from "../engine/engine-core";
import { createEditorDispatcher } from "../bridge/dispatch-facade";
import { withMdsOperation } from "../bridge/mds-client";

/**
 * Compact, machine-readable summary of the EFFECTIVE preset parameters that
 * are about to be written into clip details. Used as MDS span detail so a
 * trace can reconstruct "which preset was selected and what it applied"
 * without dumping the whole patch.
 */
export function summarizeCaptionTemplateForMds(
  template: CaptionTemplate,
): Record<string, unknown> {
  const typography = template.typography ?? {};
  const effects = template.effects ?? {};
  const layout = template.layout;
  const animation = (template as unknown as { animation?: Record<string, unknown> }).animation;
  return {
    template_id: template.id,
    name: template.name,
    category: template.category,
    font_family: typography.fontFamily,
    font_size: typography.fontSize,
    font_weight: typography.fontWeight,
    text_transform: typography.textTransform,
    alignment: layout?.align,
    fill: (template as unknown as { fill?: unknown }).fill,
    stroke: effects.stroke
      ? { color: effects.stroke.color, width: effects.stroke.width }
      : null,
    shadow: effects.shadow
      ? { color: effects.shadow.color, x: effects.shadow.x, y: effects.shadow.y, blur: effects.shadow.blur }
      : null,
    glow: effects.glow
      ? { color: effects.glow.color, radius: effects.glow.radius, intensity: effects.glow.intensity }
      : null,
    layout: layout ?? null,
    animation: animation ?? null,
  };
}

// Lock 1: non-React module, so the facade is bound once at module level over
// engineStore.dispatch (same pattern as use-timeline-events.ts). Template
// application then reaches the native store instead of stopping at the TS one.
const dispatchIntent = createEditorDispatcher((command, opts) =>
  engineStore.dispatch(command, opts),
);

// A caption word as stored in clip.details.words. Only the power-word flags
// are needed to expand `activeTypography`.
interface WordFlag {
	is_keyword?: boolean;
	is_power?: boolean;
}

// Build the details patch for a template. Shared by the preset gallery panel
// and the template-suite parity/snapshot tests so the Rust export pipeline
// sees exactly what the UI writes into clip details.
//
// When `words` is supplied (the clip's current word breakdown), any
// `wordBehavior.activeTypography` is expanded into the per-word override maps
// applied to power / keyword words. This keeps the native export and the
// Preview renderer on the exact same code path as the manual panel overrides.
export function buildTemplateDetailsPatch(
	template: CaptionTemplate,
	words?: WordFlag[],
): Record<string, unknown> {
	// Build the effects object in the layered format that the
	// renderer and EffectsSection expect:
	//   { enabled: boolean, layers: [{ ...props, opacity, enabled }] }
	const effects: Record<string, unknown> = {};

	// TXT-004: authored `layers` win over the single-object shorthand;
	// opacities declared by the template are honoured (previously shadow/
	// stroke opacity was forced to 1). Single-object templates expand to
	// exactly one layer as before, so existing preset visuals are unchanged.
	if (template.effects?.shadow) {
		const s = template.effects.shadow;
		effects.shadow = {
			enabled: true,
			layers:
				s.layers && s.layers.length > 0
					? s.layers.map((l) => ({
							x: l.x,
							y: l.y,
							blur: l.blur ?? 0,
							color: l.color,
							opacity: l.opacity ?? 1,
							enabled: true,
						}))
					: [
							{
								x: s.x,
								y: s.y,
								blur: s.blur ?? 0,
								color: s.color,
								opacity: s.opacity ?? 1,
								enabled: true,
							},
						],
		};
	} else {
		effects.shadow = { enabled: false, layers: [] };
	}

	if (template.effects?.glow) {
		const g = template.effects.glow;
		effects.glow = {
			enabled: true,
			layers:
				g.layers && g.layers.length > 0
					? g.layers.map((l) => ({
							color: l.color,
							blur: l.blur ?? l.radius ?? 18,
							intensity: l.intensity ?? 1,
							spread: l.spread ?? 0,
							opacity: l.opacity ?? 1,
							enabled: true,
						}))
					: [
							{
								color: g.color,
								blur: g.radius ?? 18,
								intensity: g.intensity ?? 1,
								spread: 0,
								opacity: g.opacity ?? 1,
								enabled: true,
							},
						],
		};
	} else {
		effects.glow = { enabled: false, layers: [] };
	}

	// When width < 1, treat as fraction of font size (e.g. 0.05 * 120 = 6px).
	const strokePxOf = (w: number) =>
		w < 1 ? w * (template.typography.fontSize ?? 120) : w;
	if (template.effects?.stroke) {
		const st = template.effects.stroke;
		effects.stroke = {
			enabled: true,
			layers:
				st.layers && st.layers.length > 0
					? st.layers.map((l) => ({
							color: l.color,
							width: strokePxOf(l.width),
							opacity: l.opacity ?? 1,
							enabled: true,
						}))
					: [
							{
								color: st.color,
								width: strokePxOf(st.width),
								opacity: st.opacity ?? 1,
								enabled: true,
							},
						],
		};
	} else {
		effects.stroke = { enabled: false, layers: [] };
	}

	if (template.effects?.outline) {
		const o = template.effects.outline;
		effects.outline = {
			enabled: true,
			layers:
				o.layers && o.layers.length > 0
					? o.layers.map((l) => ({
							color: l.color,
							width: strokePxOf(l.width),
							opacity: l.opacity ?? 1,
							enabled: true,
						}))
					: [
							{
								color: o.color,
								width: strokePxOf(o.width),
								opacity: o.opacity ?? 1,
								enabled: true,
							},
						],
		};
	} else {
		effects.outline = { enabled: false, layers: [] };
	}

	// ── Power-word active typography ───────────────────────────────────────
	// Expand `wordBehavior.activeTypography` into the existing per-word
	// override maps so the Preview renderer AND the native export pick it up
	// through the same tested path used by the subtitle panel. `fontSize` is a
	// multiplier on the template's base font size (absolute px here).
	const activeTypography: ActiveTypography | undefined =
		template.wordBehavior?.activeTypography;
	const wordFontFamilies: Record<string, string> = {};
	const wordWeights: Record<string, number | string> = {};
	const wordFontStyles: Record<string, string> = {};
	const wordSizes: Record<string, number> = {};
	const wordTextTransforms: Record<string, string> = {};
	const wordGradients: Record<string, unknown> = {};
	if (activeTypography && words && words.length > 0) {
		const baseSize = template.typography.fontSize ?? 120;
		words.forEach((w, idx) => {
			if (!w.is_keyword && !w.is_power) return;
			const key = String(idx);
			if (activeTypography.fontFamily !== undefined)
				wordFontFamilies[key] = activeTypography.fontFamily;
			if (activeTypography.fontWeight !== undefined)
				wordWeights[key] = activeTypography.fontWeight;
			if (activeTypography.fontStyle !== undefined)
				wordFontStyles[key] = activeTypography.fontStyle;
			if (activeTypography.fontSize !== undefined)
				wordSizes[key] = Math.round(baseSize * activeTypography.fontSize);
			if (activeTypography.textTransform !== undefined)
				wordTextTransforms[key] = activeTypography.textTransform;
			if (activeTypography.gradient !== undefined)
				wordGradients[key] = activeTypography.gradient;
		});
	}

	const hasBackground =
		template.colors.background &&
		template.colors.background !== "transparent";

	return {
		// Typography
		fontFamily: template.typography.fontFamily,
		fontWeight: template.typography.fontWeight ?? 400,
		fontSize: template.typography.fontSize,
		textTransform: template.typography.textTransform ?? "none",
		letterSpacing: template.typography.letterSpacing
			? `${template.typography.letterSpacing}px`
			: "normal",
		fontStyle: template.typography.fontStyle ?? "normal",
		lineHeight: template.typography.lineHeight ?? 1.2,
		textDecoration: "none",

		// Colors
		color: template.colors.text ?? "#FFFFFF",
		activeColor:
			template.wordBehavior?.activeWordColor ??
			template.colors.highlight ??
			template.colors.text ??
			"#FFFFFF",
		appearedColor: template.colors.muted ?? template.colors.text ?? "#FFFFFF",
		activeFillColor:
			template.wordBehavior?.highlightBackground ?? "transparent",
		isKeywordColor: template.colors.highlight ?? "transparent",

		// Effects (layered format)
		effects,

		// Clear legacy flat effect properties so they don't
		// conflict with the new effects object.
		boxShadow: null,
		glow: null,
		borderWidth: 0,
		borderColor: "transparent",

		// Blur / backdrop — for blurInactive mode the per-word
		// blur in CaptionWord handles inactive-word blurring, so
		// don't set a container-level blur that would make
		// ALL words blurry. Store the per-word blur amount in
		// a separate field so CaptionWord can still read it.
		blur: template.wordBehavior?.mode === "blurInactive"
			? 0
			: (template.effects?.blur?.amount ?? 0),
		wordBlurAmount: template.wordBehavior?.mode === "blurInactive"
			? (template.effects?.blur?.amount ?? 0)
			: undefined,
		backdropBlur: template.effects?.backdropBlur ?? 0,

		// Word behavior
		wordBehavior: template.wordBehavior ?? { mode: "plain" },

		// Animation — canonical shape owned by the Animations sections and
		// both renderers (TXT-002 retired the legacy flat
		// `animation`/`animationDuration` writers; readers keep their
		// legacy fallbacks for clips saved before this change).
		animations:
			template.animation.entry === "none"
				? { in: null, out: null, loop: null }
				: {
						in: { name: template.animation.entry },
						out: null,
						loop: null,
					},
		animDurationMs: template.animation.durationMs ?? 200,
		perWordStaggerMs: template.animation.perWordStaggerMs ?? 0,

		// Layout
		textAlign: template.layout?.align ?? "center",
		borderRadius: template.layout?.borderRadius ?? 0,
		// TXT-016 (D4): no containerPaddingX/Y written into applied clips —
		// boxPaddingX/Y below are the single canonical representation
		// (template layout.containerPadding* remains the authoring input).

		// Box background — enable when the template defines a
		// background color so the BackgroundSection and renderer
		// pick it up correctly.
		boxBackgroundEnabled: hasBackground,
		boxColor: hasBackground ? template.colors.background : "transparent",
		// TXT-004: honour a declared boxOpacity; default stays 0.8 (the
		// Rust builder's default) so existing templates render identically.
		boxOpacity: template.layout?.boxOpacity ?? 0.8,
		boxStyle: "solid",
		// TXT-004: layout.maxWidth has a live reader (player styles);
		// layout.lineGap has none yet and is deliberately not applied.
		...(template.layout?.maxWidth !== undefined
			? { maxWidth: template.layout.maxWidth }
			: {}),
		boxRadius: template.layout?.borderRadius ?? 8,
		boxRadiusLinked: true,
		boxRadiusTL: template.layout?.borderRadius ?? 8,
		boxRadiusTR: template.layout?.borderRadius ?? 8,
		boxRadiusBL: template.layout?.borderRadius ?? 8,
		boxRadiusBR: template.layout?.borderRadius ?? 8,
		boxPaddingX: template.layout?.containerPaddingX ?? 16,
		boxPaddingY: template.layout?.containerPaddingY ?? 8,

		// Clear the legacy backgroundColor (the box background
		// is now driven by boxBackgroundEnabled + boxColor).
		backgroundColor: "transparent",

		// Clear stale details.background so the AbsoluteFill
		// wrapper doesn't show a previous dark background.
		background: "transparent",

		// Clear all per-word overrides from any previous edits, then re-apply
		// the power-word active typography expansion (if any).
		wordColors: {},
		wordWeights,
		wordFontStyles,
		wordFontFamilies,
		wordDecorations: {},
		wordSizes,
		wordLetterSpacings: {},
		wordWordSpacings: {},
		wordTextTransforms,
		wordTextAligns: {},
		wordGradients,
		wordShadows: {},
		wordGlows: {},
		wordStrokes: {},
		wordOutlines: {},
		wordBackgrounds: {},
		wordXs: {},
		wordYs: {},
		wordRotations: {},
		wordScales: {},
		wordOpacities: {},
	};
}

// Apply a template to the given caption clip ids. Thin wrapper used by the
// preset gallery panel; kept here so tests can exercise the same code path.
export function applyCaptionTemplate(
	template: CaptionTemplate,
	clipIds: string[],
): void {
	if (clipIds.length === 0) return;
	const state = engineStore.getState();
	const effectiveSummary = summarizeCaptionTemplateForMds(template);
	withMdsOperation(
		"fe-bridge",
		"preset_apply",
		{
			input_id: `preset:${template.id}`,
			detail: JSON.stringify({
				effective_params: effectiveSummary,
				target_clips: clipIds.length,
			}),
		},
		() => {
			for (const clipId of clipIds) {
				const clip = state.clips[clipId];
				const words = (clip?.details?.words as WordFlag[] | undefined) ?? [];
				const patch = buildTemplateDetailsPatch(template, words);
				void dispatchIntent(
					updateDetails(clipId, {
						...patch,
						appliedTemplateId: template.id,
					}),
				).catch((error: unknown) => {
					console.error("[caption-template-apply] native template mirror failed", error);
				});
			}
		},
	);
}
