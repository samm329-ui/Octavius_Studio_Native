/**
 * bridge/mds-visual.ts
 *
 * Visual-state evidence collection for OCTAVIUS MDS (frontend side).
 *
 * No diagnostic UI and no continuous DOM serialization: records are captured
 * only on explicit request (preset apply, manual snapshot, scenario steps).
 * Evidence is collected from real measurements:
 *  - `getBoundingClientRect()` geometry, ancestor clipping and overflow;
 *  - `getComputedStyle()` style properties;
 *  - text content hashed with FNV-1a (never raw private text) plus `Range`
 *    client rects for line count / glyph bounds;
 *  - render-path metadata (`dom` vs `canvas`) and optional caller-provided
 *    render evidence;
 *  - optional bounded 2D-canvas pixel sampling (never a GPU/WebGL readback).
 *
 * A CSS-only record can never prove a GPU defect; pixel evidence is only
 * attached when an actual RGBA buffer is available. The Rust evaluator
 * (`evaluate_visual_record`) performs expected-vs-actual comparison.
 */

export interface MdsGeometry {
	x: number;
	y: number;
	width: number;
	height: number;
	transformed_bounds?: [number, number, number, number];
	clipping_bounds?: [number, number, number, number];
	overflow?: string;
}

export interface MdsVisualStyle {
	foreground_color?: string;
	background_color?: string;
	background_opacity?: number;
	opacity?: number;
	border?: string;
	shadow?: string;
	blur?: string;
	blend_mode?: string;
	visibility?: string;
	transform?: string;
	z_index?: string;
	clip_path?: string;
}

export interface MdsTextLayout {
	content_hash?: string;
	content_length?: number;
	font_family?: string;
	font_size?: string;
	font_weight?: string;
	line_height?: string;
	letter_spacing?: string;
	alignment?: string;
	line_count?: number;
	glyph_bounds?: [number, number, number, number];
	text_bounds?: [number, number, number, number];
	overflow?: boolean;
	clipped?: boolean;
	render_path?: string;
}

export interface MdsRenderEvidence {
	render_target?: string;
	texture_format?: string;
	texture_dimensions?: [number, number];
	render_pass?: string;
	draw_call_identity?: string;
	frame_id?: string;
	source?: string;
}

export interface MdsExpectedVisualProps {
	background?: string;
	background_transparent?: boolean;
	background_opacity?: number;
	foreground_color?: string;
	opacity?: number;
	visible?: boolean;
	text_content_hash?: string;
	font_family?: string;
	font_size?: string;
	line_count?: number;
	overflow?: string;
	clipping_region?: [number, number, number, number];
}

export interface MdsRegionRect {
	x: number;
	y: number;
	width: number;
	height: number;
}

export interface MdsFramePixelEvidence {
	frame_id?: string;
	frame_width: number;
	frame_height: number;
	region: MdsRegionRect;
	sampled_pixels: number;
	total_pixels_in_region: number;
	mean_rgba: [number, number, number, number];
	min_alpha: number;
	max_alpha: number;
	non_transparent_ratio: number;
	semi_transparent_ratio: number;
	opaque_ratio: number;
	background_detected: boolean;
	sampling_stride: number;
	note?: string;
}

export interface MdsVisualStateRecord {
	schema_version: number;
	captured_at_ms: number;
	object_id: string;
	component_id?: string;
	project_id?: string;
	timeline_item_id?: string;
	frame_id?: string;
	geometry: MdsGeometry;
	style: MdsVisualStyle;
	text: MdsTextLayout;
	render: MdsRenderEvidence;
	expected?: MdsExpectedVisualProps;
	differences?: unknown[];
	pixel_evidence?: MdsFramePixelEvidence;
}

export interface CaptureVisualOptions {
	objectId: string;
	componentId?: string;
	projectId?: string;
	timelineItemId?: string;
	frameId?: string;
	expected?: MdsExpectedVisualProps;
	render?: MdsRenderEvidence;
	/** Optional 2D-canvas pixel sampling region (bounded, on-demand only). */
	pixelRegion?: MdsRegionRect;
}

/** FNV-1a 32-bit hash, hex prefixed so the algorithm is explicit. */
export function fnv1aHex(input: string): string {
	let hash = 0x811c9dc5;
	for (let i = 0; i < input.length; i += 1) {
		hash ^= input.charCodeAt(i);
		hash = Math.imul(hash, 0x01000193) >>> 0;
	}
	return `fnv1a:${hash.toString(16).padStart(8, "0")}`;
}

function parseCssAlpha(color: string | null | undefined): number | undefined {
	if (!color) return undefined;
	const trimmed = color.trim().toLowerCase();
	if (trimmed === "transparent") return 0;
	const rgba = /^rgba?\(([^)]+)\)$/.exec(trimmed);
	if (!rgba) return undefined;
	const parts = rgba[1].split(",").map((p) => p.trim());
	if (parts.length >= 4) {
		const a = Number.parseFloat(parts[3]);
		return Number.isFinite(a) ? a : undefined;
	}
	return 1;
}

function roundRect(rect: DOMRect): [number, number, number, number] {
	return [
		Math.round(rect.left * 100) / 100,
		Math.round(rect.top * 100) / 100,
		Math.round(rect.width * 100) / 100,
		Math.round(rect.height * 100) / 100,
	];
}

function collectClippingBounds(el: Element, own: DOMRect): [number, number, number, number] | undefined {
	let left = own.left;
	let top = own.top;
	let right = own.right;
	let bottom = own.bottom;
	let clipped = false;
	let node: Element | null = el.parentElement;
	let depth = 0;
	while (node && depth < 12) {
		const style = window.getComputedStyle(node);
		if (
			style.overflow === "hidden" ||
			style.overflow === "clip" ||
			style.overflowX === "hidden" ||
			style.overflowY === "hidden"
		) {
			const r = node.getBoundingClientRect();
			left = Math.max(left, r.left);
			top = Math.max(top, r.top);
			right = Math.min(right, r.right);
			bottom = Math.min(bottom, r.bottom);
			clipped = true;
		}
		node = node.parentElement;
		depth += 1;
	}
	if (!clipped) return undefined;
	return [
		Math.round(left * 100) / 100,
		Math.round(top * 100) / 100,
		Math.round(Math.max(0, right - left) * 100) / 100,
		Math.round(Math.max(0, bottom - top) * 100) / 100,
	];
}

function collectTextLayout(el: Element, style: CSSStyleDeclaration): MdsTextLayout {
	const text = el.textContent ?? "";
	const layout: MdsTextLayout = {
		font_family: style.fontFamily || undefined,
		font_size: style.fontSize || undefined,
		font_weight: style.fontWeight || undefined,
		line_height: style.lineHeight || undefined,
		letter_spacing: style.letterSpacing || undefined,
		alignment: style.textAlign || undefined,
	};
	if (text.length === 0) {
		return layout;
	}
	layout.content_hash = fnv1aHex(text);
	layout.content_length = text.length;

	const scrollOverflowX = el.scrollWidth > el.clientWidth + 1;
	const scrollOverflowY = el.scrollHeight > el.clientHeight + 1;
	const overflow = scrollOverflowX || scrollOverflowY;
	layout.overflow = overflow;
	layout.clipped =
		overflow &&
		(style.overflow === "hidden" ||
			style.overflow === "clip" ||
			style.overflowX === "hidden" ||
			style.overflowY === "hidden");

	if (typeof document !== "undefined" && typeof document.createRange === "function") {
		try {
			const range = document.createRange();
			range.selectNodeContents(el);
			const rects = Array.from(range.getClientRects()).filter(
				(r) => r.width > 0 && r.height > 0,
			);
			if (rects.length > 0) {
				const tops = new Set<number>();
				let minX = Number.POSITIVE_INFINITY;
				let minY = Number.POSITIVE_INFINITY;
				let maxX = Number.NEGATIVE_INFINITY;
				let maxY = Number.NEGATIVE_INFINITY;
				for (const r of rects) {
					tops.add(Math.round(r.top));
					minX = Math.min(minX, r.left);
					minY = Math.min(minY, r.top);
					maxX = Math.max(maxX, r.right);
					maxY = Math.max(maxY, r.bottom);
				}
				layout.line_count = tops.size;
				layout.glyph_bounds = [
					Math.round(minX * 100) / 100,
					Math.round(minY * 100) / 100,
					Math.round((maxX - minX) * 100) / 100,
					Math.round((maxY - minY) * 100) / 100,
				];
			}
			range.detach?.();
		} catch {
			// Range measurement is best-effort; geometry still carries bounds.
		}
	}
	return layout;
}

/**
 * Mirror of the Rust `analyze_rgba_region` thresholds for bounded on-demand
 * 2D-canvas sampling. GPU/preview pixel evidence comes from the Rust pipeline,
 * never from a WebGL readback here.
 */
export function analyzeRgbaRegionTs(
	rgba: Uint8ClampedArray | Uint8Array,
	width: number,
	height: number,
	region: MdsRegionRect,
	frameId?: string,
	maxSamples = 65_536,
): MdsFramePixelEvidence | null {
	if (width <= 0 || height <= 0) return null;
	const expectedLen = width * height * 4;
	if (rgba.length < expectedLen) return null;
	const x0 = Math.max(0, Math.floor(region.x));
	const y0 = Math.max(0, Math.floor(region.y));
	const x1 = Math.min(width, Math.floor(region.x + region.width));
	const y1 = Math.min(height, Math.floor(region.y + region.height));
	const rw = x1 - x0;
	const rh = y1 - y0;
	if (rw <= 0 || rh <= 0) return null;
	const totalPixels = rw * rh;
	const stride = Math.max(1, Math.ceil(Math.sqrt(totalPixels / maxSamples)));
	let sampled = 0;
	let sumR = 0;
	let sumG = 0;
	let sumB = 0;
	let sumA = 0;
	let minAlpha = 255;
	let maxAlpha = 0;
	let nonTransparent = 0;
	let semiTransparent = 0;
	let opaque = 0;
	for (let y = y0; y < y1; y += stride) {
		for (let x = x0; x < x1; x += stride) {
			const idx = (y * width + x) * 4;
			const r = rgba[idx];
			const g = rgba[idx + 1];
			const b = rgba[idx + 2];
			const a = rgba[idx + 3];
			sampled += 1;
			sumR += r;
			sumG += g;
			sumB += b;
			sumA += a;
			if (a < minAlpha) minAlpha = a;
			if (a > maxAlpha) maxAlpha = a;
			if (a > 8) {
				nonTransparent += 1;
				if (a >= 248) opaque += 1;
				else semiTransparent += 1;
			}
		}
	}
	if (sampled === 0) return null;
	const nonTransparentRatio = nonTransparent / sampled;
	return {
		frame_id: frameId,
		frame_width: width,
		frame_height: height,
		region: { x: x0, y: y0, width: rw, height: rh },
		sampled_pixels: sampled,
		total_pixels_in_region: totalPixels,
		mean_rgba: [
			Math.round((sumR / sampled) * 100) / 100,
			Math.round((sumG / sampled) * 100) / 100,
			Math.round((sumB / sampled) * 100) / 100,
			Math.round((sumA / sampled) * 100) / 100,
		],
		min_alpha: minAlpha,
		max_alpha: maxAlpha,
		non_transparent_ratio: Math.round(nonTransparentRatio * 10000) / 10000,
		semi_transparent_ratio: Math.round((semiTransparent / sampled) * 10000) / 10000,
		opaque_ratio: Math.round((opaque / sampled) * 10000) / 10000,
		background_detected: nonTransparentRatio > 0.05,
		sampling_stride: stride,
	};
}

/** Bounded on-demand 2D canvas region sampling (no WebGL/WebGPU readback). */
export function sampleCanvas2dRegion(
	canvas: HTMLCanvasElement,
	region: MdsRegionRect,
	frameId?: string,
): MdsFramePixelEvidence | null {
	try {
		const ctx = canvas.getContext("2d", { willReadFrequently: false });
		if (!ctx) return null;
		const x = Math.max(0, Math.floor(region.x));
		const y = Math.max(0, Math.floor(region.y));
		const w = Math.min(canvas.width - x, Math.max(1, Math.floor(region.width)));
		const h = Math.min(canvas.height - y, Math.max(1, Math.floor(region.height)));
		if (w <= 0 || h <= 0) return null;
		const image = ctx.getImageData(x, y, w, h);
		return analyzeRgbaRegionTs(image.data, w, h, { x: 0, y: 0, width: w, height: h }, frameId);
	} catch {
		// Tainted or non-2D canvas: no pixel evidence (CSS-only record).
		return null;
	}
}

/**
 * Capture a visual-state record for one element. Returns `null` when not
 * running in a DOM environment.
 */
export function captureMdsVisualState(
	el: Element | null,
	opts: CaptureVisualOptions,
): MdsVisualStateRecord | null {
	if (!el || typeof window === "undefined" || typeof window.getComputedStyle !== "function") {
		return null;
	}
	const rect = el.getBoundingClientRect();
	const style = window.getComputedStyle(el);
	const overflow = style.overflow || undefined;
	const geometry: MdsGeometry = {
		x: Math.round(rect.left * 100) / 100,
		y: Math.round(rect.top * 100) / 100,
		width: Math.round(rect.width * 100) / 100,
		height: Math.round(rect.height * 100) / 100,
		transformed_bounds: roundRect(rect),
		overflow,
	};
	const clipping = collectClippingBounds(el, rect);
	if (clipping) geometry.clipping_bounds = clipping;

	const bgColor = style.backgroundColor || undefined;
	const bgAlpha = parseCssAlpha(bgColor);
	const visualStyle: MdsVisualStyle = {
		foreground_color: style.color || undefined,
		background_color: bgColor,
		background_opacity: bgAlpha,
		opacity: Number.isFinite(Number.parseFloat(style.opacity))
			? Number.parseFloat(style.opacity)
			: undefined,
		border: style.border || undefined,
		shadow: style.boxShadow && style.boxShadow !== "none" ? style.boxShadow : undefined,
		blur: style.filter && style.filter !== "none" ? style.filter : undefined,
		blend_mode: style.mixBlendMode || undefined,
		visibility: style.visibility || undefined,
		transform: style.transform && style.transform !== "none" ? style.transform : undefined,
		z_index: style.zIndex || undefined,
		clip_path: style.clipPath && style.clipPath !== "none" ? style.clipPath : undefined,
	};

	const text = collectTextLayout(el, style);
	const hasCanvas =
		el.tagName === "CANVAS" || (typeof el.querySelector === "function" && el.querySelector("canvas") !== null);
	text.render_path = hasCanvas ? "canvas" : "dom";

	let pixelEvidence: MdsFramePixelEvidence | undefined;
	if (opts.pixelRegion && typeof HTMLCanvasElement !== "undefined" && el instanceof HTMLCanvasElement) {
		pixelEvidence = sampleCanvas2dRegion(el, opts.pixelRegion, opts.frameId) ?? undefined;
	}

	const record: MdsVisualStateRecord = {
		schema_version: 1,
		captured_at_ms: Date.now(),
		object_id: opts.objectId,
		component_id: opts.componentId,
		project_id: opts.projectId,
		timeline_item_id: opts.timelineItemId,
		frame_id: opts.frameId,
		geometry,
		style: visualStyle,
		text,
		render: {
			source: "dom_computed_style",
			...(opts.render ?? {}),
		},
		expected: opts.expected,
	};
	if (pixelEvidence) record.pixel_evidence = pixelEvidence;
	return record;
}
