// Part 1 of the split module (mechanical; logic unchanged).
import type { Transform } from "../../engine/engine-core";
import { applyOpacityToColor, resolveCanonicalBoxPadding } from "../../render/shared/caption-box-style";
import { resolveSharedTextStyle } from "./text-style-defaults";

// TXT-003: the opacity-folding helper lives in exactly one place
// (render/shared/caption-box-style.ts, mirroring Rust fold_layer_rgba).
// Re-exported here for existing internal importers.
export { applyOpacityToColor };


export interface MediaCrop {
	x: number;
	y: number;
	width: number;
	height: number;
}

export interface MediaBoxShadow {
	x: number;
	y: number;
	blur: number;
	color: string;
}

/** Details bag consumed by the media/text/container style calculators. */
export interface MediaDetails {
	[key: string]: unknown;
	width?: number | string;
	height?: number | string;
	borderRadius?: number | string;
	borderWidth?: number;
	borderColor?: string;
	boxShadow?: MediaBoxShadow;
	crop?: MediaCrop;
	cropLeft?: number;
	cropRight?: number;
	cropTop?: number;
	cropBottom?: number;
	fontSize?: number | string;
	transformOrigin?: string;
	backgroundColor?: string;
	left?: number;
	top?: number;
	rotate?: number;
	scale?: number;
	opacity?: number | string;
	blur?: number;
	brightness?: number;
	contrast?: number;
	saturation?: number;
}

export interface IImage {
	type: "image";
	details: MediaDetails;
}

export interface IText {
	type: "text";
	details: MediaDetails & {
		textDecoration?: string;
		fontFamily?: string;
		fontWeight?: string | number;
		fontStyle?: string;
		lineHeight?: string | number;
		letterSpacing?: string | number;
		wordSpacing?: string | number;
		wordWrap?: string;
		wordBreak?: string;
		textTransform?: string;
		textAlign?: string;
		color?: string;
		direction?: string;
		writingMode?: string;
		maxWidth?: number | string;
	};
}

export interface ITrackItem {
	type: string;
	details: MediaDetails;
	transform?: Partial<Transform>;
}

export const calculateMediaStyles = (
	details: ITrackItem["details"],
	crop?: Partial<MediaCrop>,
	canvasSize?: { width: number; height: number },
): React.CSSProperties => {
	const targetWidth = canvasSize?.width || details.width;
	const targetHeight = canvasSize?.height || details.height;

	// Support both old crop object and new individual crop properties
	let cropLeft = 0;
	let cropTop = 0;
	let cropRight = 0;
	let cropBottom = 0;

	if (
		details.cropLeft !== undefined ||
		details.cropRight !== undefined ||
		details.cropTop !== undefined ||
		details.cropBottom !== undefined
	) {
		// New individual crop properties (percentages)
		cropLeft = Number(details.cropLeft ?? 0);
		cropRight = Number(details.cropRight ?? 0);
		cropTop = Number(details.cropTop ?? 0);
		cropBottom = Number(details.cropBottom ?? 0);
	} else if (crop) {
		// Old crop object format
		const cw = Number(crop.width || targetWidth || 1920);
		const ch = Number(crop.height || targetHeight || 1080);
		cropLeft = crop.x ? (Number(crop.x) / cw) * 100 : 0;
		cropTop = crop.y ? (Number(crop.y) / ch) * 100 : 0;
		cropRight = crop.width ? ((cw - Number(crop.width)) / cw) * 100 : 0;
		cropBottom = crop.height ? ((ch - Number(crop.height)) / ch) * 100 : 0;
	}

	const clipPath = `inset(${cropTop}% ${cropRight}% ${cropBottom}% ${cropLeft}%)`;

	return {
		pointerEvents: "none",
		position: "absolute",
		top: 0,
		left: 0,
		width: targetWidth || "100%",
		height: targetHeight || "100%",
		boxShadow: [
			`0 0 0 ${details.borderWidth}px ${details.borderColor}`,
			details.boxShadow
				? `${details.boxShadow.x}px ${details.boxShadow.y}px ${details.boxShadow.blur}px ${details.boxShadow.color}`
				: "",
		]
			.filter(Boolean)
			.join(", "),
		clipPath,
		overflow: "hidden",
	} as React.CSSProperties;
};

/**
 * TXT-032D (approved D1/D2, TXT-032C ruling): ALL eligible stroke layers in
 * paint order for layered rendering — width-descending, stable for equal
 * widths (authored relative order retained; last authored equal layer
 * paints last/on top, matching the TXT-032B Rust painter). Eligibility
 * mirrors the Rust IR: kind must be enabled, per-layer `enabled:false`
 * excluded, width > 0. A genuine active border stroke
 * (`borderWidth > 0`) joins as an extra layer under the same ordering
 * (D2); the migration-neutralised carrier has width 0 and never
 * reappears. Authored data is never mutated — this returns a sorted copy.
 * Single-value reads (bar/dock slot) use first-eligible instead (D3).
 */
export interface StrokePaintLayer {
	width: number;
	color: string;
}

export const resolveStrokePaintLayers = (
	details: IText["details"],
): StrokePaintLayer[] => {
	const fx = (details as any)?.effects?.stroke as
		| { enabled?: boolean; layers?: Array<{ color?: string; width?: number; opacity?: number; enabled?: boolean }> }
		| undefined;
	const layers: StrokePaintLayer[] = [];
	if (fx?.enabled) {
		for (const l of fx.layers ?? []) {
			if (l?.enabled === false) continue;
			const width = Number(l?.width ?? 0);
			if (!(width > 0)) continue;
			layers.push({
				width,
				color: applyOpacityToColor(l?.color ?? "#000000", l?.opacity ?? 1),
			});
		}
	}
	const borderWidth = Number((details as any)?.borderWidth ?? 0);
	if (borderWidth > 0) {
		layers.push({
			width: borderWidth,
			color: String((details as any)?.borderColor || "#000000"),
		});
	}
	// Array.prototype.sort is stable (ES2019): equal widths keep authored order.
	return layers.sort((a, b) => b.width - a.width);
};

export const calculateTextStyles = (
	details: IText["details"],
	// TXT-017 (D3): rendering-domain hint from callers that know the clip
	// type (mirrors Rust `is_caption`: Caption clips OR wordBehavior-bearing
	// details). Caption glow is clamped (min(blur,14), ×0.4 second pass);
	// plain-text glow is unclamped (×0.5). The domain distinction is
	// intentional and preserved — only the resolver's previous
	// one-formula-for-all behaviour is corrected.
	isCaptionClip?: boolean,
): React.CSSProperties => {
	const isCaption =
		isCaptionClip ?? (details as any).wordBehavior !== undefined;
	const gradient = details.textGradient as
		| {
				enabled?: boolean;
				type?: string;
				colorA?: string;
				colorB?: string;
				angle?: number;
				gradient?: string;
		  }
		| undefined;
	const glow = details.glow as
		| {
				enabled?: boolean;
				color?: string;
				blur?: number;
				opacity?: number;
				intensity?: number;
				spread?: number;
		  }
		| undefined;
	const boxShadow = details.boxShadow as
		| { x: number; y: number; blur: number; color: string }
		| undefined;
	const effects = (details as any).effects as
		| {
				shadow?: {
					enabled: boolean;
					layers: Array<{
						x: number;
						y: number;
						blur: number;
						color: string;
						opacity?: number;
						enabled?: boolean;
					}>;
				};
				glow?: {
					enabled: boolean;
					layers: Array<{
						color: string;
						blur: number;
						intensity?: number;
						spread?: number;
						opacity?: number;
						enabled?: boolean;
					}>;
				};
				stroke?: {
					enabled: boolean;
					layers: Array<{
						color: string;
						width: number;
						opacity?: number;
						enabled?: boolean;
					}>;
				};
				outline?: {
					enabled: boolean;
					layers: Array<{
						color: string;
						width: number;
						offset?: number;
						opacity?: number;
						enabled?: boolean;
					}>;
				};
		  }
		| undefined;
	// Structured shadow stack (text shadow + glow layers). Used to build the
	// CSS `text-shadow` string for solid fills, or a `drop-shadow` filter for
	// gradient fills (see below).
	const shadowStack: Array<{ x: number; y: number; blur: number; color: string }> = [];
	if (effects?.shadow?.enabled) {
		for (const l of effects.shadow.layers ?? []) {
			if (l.enabled === false) continue;
			shadowStack.push({
				x: l.x ?? 0,
				y: l.y ?? 0,
				blur: l.blur ?? 0,
				color: applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 0.5),
			});
		}
	} else if (boxShadow) {
		shadowStack.push({
			x: boxShadow.x ?? 0,
			y: boxShadow.y ?? 0,
			blur: boxShadow.blur ?? 0,
			color: boxShadow.color,
		});
	}
	if (effects?.glow?.enabled) {
		for (const l of effects.glow.layers ?? []) {
			if (l.enabled === false) continue;
			const intensity = l.intensity ?? 1;
			const spread = (l as { spread?: number }).spread ?? 0;
			// TXT-017 (D3): canonical per-domain radius. Spread widens the
			// shared radius before the second pass — mirrors the native
			// GlowIR emission (caption clamp14 ×0.4 / plain unclamped ×0.5).
			const r = isCaption
				? Math.min(l.blur ?? 18, 14) * intensity + spread
				: (l.blur ?? 18) * intensity + spread;
			const color = applyOpacityToColor(l.color ?? "#FFFFFF", l.opacity ?? 1);
			shadowStack.push({ x: 0, y: 0, blur: r, color });
			shadowStack.push({ x: 0, y: 0, blur: r * (isCaption ? 0.4 : 0.5), color });
		}
	} else if (glow?.enabled) {
		// Legacy single glow: caption clamp+intensity+spread, plain raw
		// blur only (mirrors Rust legacy GlowIR).
		const rawBlur = glow.blur ?? 18;
		const radius = isCaption
			? Math.min(rawBlur, 14) * (glow.intensity ?? 1) + (glow.spread ?? 0)
			: rawBlur;
		shadowStack.push({
			x: 0,
			y: 0,
			blur: radius,
			color: applyOpacityToColor(glow.color ?? "#B7A9E8", glow.opacity ?? 1),
		});
	}
	const textShadows = shadowStack.map(
		(s) => `${s.x}px ${s.y}px ${s.blur}px ${s.color}`,
	);
	const width = Number(details.width) || 600;
	const height = Number(details.height) || Number(details.fontSize) || 120;
	const borderRadius = Number(details.borderRadius) || 0;
	const gradientBackground =
		gradient?.gradient ||
		(gradient?.type === "radial"
			? `radial-gradient(circle, ${gradient.colorA || "#ffffff"}, ${gradient.colorB || "#B7A9E8"})`
			: `linear-gradient(${gradient?.angle ?? 90}deg, ${gradient?.colorA || "#ffffff"}, ${gradient?.colorB || "#B7A9E8"})`);

	// Resolve stroke (effects.stroke.layers first, then legacy borderWidth).
	let strokeColor = "transparent";
	let strokeWidth = 0;
	if (effects?.stroke?.enabled) {
		for (const l of effects.stroke.layers ?? []) {
			if (l.enabled === false) continue;
			strokeColor = applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 1);
			strokeWidth = l.width;
			break;
		}
	} else if ((details.borderWidth as number) > 0) {
		strokeColor = (details.borderColor as string) || "transparent";
		strokeWidth = details.borderWidth as number;
	}

	// Resolve outline (effects.outline.layers).
	let outlineColor = "transparent";
	let outlineWidth = 0;
	if (effects?.outline?.enabled) {
		for (const l of effects.outline.layers ?? []) {
			if (l.enabled === false) continue;
			outlineColor = applyOpacityToColor(l.color ?? "#000000", l.opacity ?? 1);
			outlineWidth = l.width;
			break;
		}
	}

	// Box background (when the caption has the new box model enabled).
	const useBoxBackground = Boolean((details as any).boxBackgroundEnabled);
	const boxColor = (details as any).boxColor as string | undefined;
	const boxStyle = ((details as any).boxStyle as string) ?? "solid";
	const boxOpacity =
		(details as any).boxOpacity !== undefined
			? Number((details as any).boxOpacity)
			: 0.8;
	// TXT-016 (D4): canonical chain (box ?? container ?? scalar ?? 16/8) —
	// container-only legacy clips now preview with their authored padding
	// instead of defaults, matching Rust renderer resolution.
	const { padX: boxPadX, padY: boxPadY } = resolveCanonicalBoxPadding(details as any);
	const boxRadius = ((details as any).boxRadius as number) ?? 8;
	const boxRadiusTL = ((details as any).boxRadiusTL as number) ?? boxRadius;
	const boxRadiusTR = ((details as any).boxRadiusTR as number) ?? boxRadius;
	const boxRadiusBL = ((details as any).boxRadiusBL as number) ?? boxRadius;
	const boxRadiusBR = ((details as any).boxRadiusBR as number) ?? boxRadius;
	const boxBorderWidth = ((details as any).boxBorderWidth as number) ?? 0;
	const boxBorderColor =
		((details as any).boxBorderColor as string) ?? "#ffffff";
	const boxGradientType = (details as any).boxGradientType as string | undefined;
	const boxGradientColorA = (details as any).boxGradientColorA as string | undefined;
	const boxGradientColorB = (details as any).boxGradientColorB as string | undefined;
	const boxGradientAngle = ((details as any).boxGradientAngle as number) ?? 90;
	const isTransparent = !boxColor || boxColor === "transparent" || boxColor.trim() === "";
	// Solid fill only — gradient/glass handled via backgroundImage.
	const boxRgba = useBoxBackground && !isTransparent && boxStyle === "solid"
		? applyOpacityToColor(boxColor!, boxOpacity)
		: useBoxBackground && boxStyle === "glass" && !isTransparent
		? `rgba(255, 255, 255, ${boxOpacity * 0.15})`
		: undefined;
	const boxGradientOn = useBoxBackground && boxStyle === "gradient" && boxGradientColorA && boxGradientColorB;
	const boxBackgroundImage = boxGradientOn
		? boxGradientType === "radial"
			? `radial-gradient(circle, ${boxGradientColorA}, ${boxGradientColorB})`
			: `linear-gradient(${boxGradientAngle}deg, ${boxGradientColorA}, ${boxGradientColorB})`
		: undefined;

	// Gradient fill: `background-clip: text` + transparent fill means CSS
	// paints `text-shadow` BEHIND the glyph alpha — with a transparent fill
	// the shadow bleeds through the glyph interior ("shadow inside the
	// text"). `drop-shadow()` instead traces the RENDERED alpha (the
	// gradient-clipped glyphs) and paints outside them — visually identical
	// to the native exporter's shadow-behind-fill paint order, and to this
	// preview's own solid-fill path.
	const gradientOn = gradient?.enabled === true;
	const gradientShadowFilter =
		gradientOn && shadowStack.length > 0
			? shadowStack
					.map((s) => `drop-shadow(${s.x}px ${s.y}px ${s.blur}px ${s.color})`)
					.join(" ")
			: undefined;

	// TXT-042: single shared default resolution (canonical > legacy > default).
	const shared = resolveSharedTextStyle(details as any);

	return {
		position: "relative",
		textDecoration: shared.textDecoration,
		// TXT-003: the outline was resolved above but never emitted, so an
		// outline-only clip lost its outline in the player. CSS has a single
		// text-stroke slot: stroke wins when both exist; outline is used
		// when no stroke layer is enabled. (Degraded vs native, which paints
		// every stroke/outline layer — see consumption.rs classification.)
		WebkitTextStroke: strokeWidth
			? `${strokeWidth}px ${strokeColor}`
			: outlineWidth
				? `${outlineWidth}px ${outlineColor}`
				: undefined,
		paintOrder: "stroke fill",
		textShadow: gradientOn ? undefined : textShadows.join(", ") || undefined,
		filter: gradientShadowFilter,
		padding: useBoxBackground ? `${boxPadY}px ${boxPadX}px` : undefined,
		backgroundColor: useBoxBackground ? boxRgba : undefined,
		borderRadius: useBoxBackground
			? `${boxRadiusTL}px ${boxRadiusTR}px ${boxRadiusBR}px ${boxRadiusBL}px`
			: undefined,
		border: useBoxBackground && boxBorderWidth > 0 ? `${boxBorderWidth}px solid ${boxBorderColor}` : undefined,
		fontFamily: shared.fontFamily,
		fontWeight: shared.fontWeight,
		fontStyle: shared.fontStyle,
		lineHeight: shared.lineHeight,
		letterSpacing: shared.letterSpacing,
		wordSpacing: shared.wordSpacing,
		wordWrap: details.wordWrap || "break-word",
		wordBreak: details.wordBreak || "normal",
		textTransform: shared.textTransform,
		fontSize: shared.fontSize,
		textAlign: shared.textAlign,
		color: shared.color,
		backgroundImage: boxBackgroundImage || (gradient?.enabled ? gradientBackground : undefined),
		backgroundClip: gradient?.enabled ? "text" : undefined,
		WebkitBackgroundClip: gradient?.enabled ? "text" : undefined,
		WebkitTextFillColor: gradient?.enabled ? "transparent" : undefined,
		direction: shared.direction,
		writingMode: shared.writingMode,
		maxWidth: details.maxWidth || details.width || 600,
		width: useBoxBackground ? "fit-content" as const : undefined,
		display: useBoxBackground ? "block" as const : undefined,
		marginLeft:
			useBoxBackground && (shared.textAlign === "center" || shared.textAlign === "right")
				? "auto"
				: undefined,
		marginRight:
			useBoxBackground && (shared.textAlign === "center" || shared.textAlign === "left")
				? "auto"
				: undefined,
	} as React.CSSProperties;
};
