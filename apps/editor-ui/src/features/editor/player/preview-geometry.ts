/**
 * player/preview-geometry.ts
 *
 * The single authoritative geometry model for the native Program Monitor.
 *
 * FORMULA-IDENTICAL to the Rust implementation in
 * `apps/desktop/src-tauri/src/preview_presenter/geometry.rs` — both sides
 * compute the destination rectangle from (viewport, sequence, PAR, mode).
 * The native HWND paints the frame at that rectangle; DOM overlays position
 * against the same numbers. Do NOT add a second, different computation.
 *
 * Display modes:
 *   fit     — scale = min(vw / eff_w, vh / seq_h)  (no 1x cap)
 *   fill    — scale = max(vw / eff_w, vh / seq_h)  (crop, never stretch)
 *   actual  — scale = 1  (1 sequence pixel → 1 physical pixel)
 *   custom  — scale = customScale (zoom)
 *
 * eff_w = sequenceWidth * pixelAspectRatio (square pixels → PAR = 1).
 * The composition is centered unless the user panned (pan in physical px).
 */

export type DisplayMode = "fit" | "fill" | "actual" | "custom";

export interface DisplaySettings {
	mode: DisplayMode;
	/** Zoom applied only in `custom` mode (1 = actual size). */
	customScale: number;
	/** Pan offset in physical pixels, added to the centered origin. */
	panX: number;
	panY: number;
}

export const DEFAULT_DISPLAY_SETTINGS: DisplaySettings = {
	mode: "fit",
	customScale: 1,
	panX: 0,
	panY: 0,
};

/** The fully resolved model: settings + the sequence's own geometry. */
export interface ResolvedDisplay {
	settings: DisplaySettings;
	sequenceWidth: number;
	sequenceHeight: number;
	pixelAspectNum: number;
	pixelAspectDen: number;
}

export interface DestinationRect {
	x: number;
	y: number;
	width: number;
	height: number;
}

export interface ViewportTransform {
	/** Uniform scale: surface pixels per sequence pixel. */
	scale: number;
	/** Where the composition lands inside the surface (physical px). */
	destination: DestinationRect;
	/** Blit uniforms (normalized): composition occupies offset..offset+scale. */
	uvScale: [number, number];
	uvOffset: [number, number];
}

export function squarePixels(
	settings: DisplaySettings,
	sequenceWidth: number,
	sequenceHeight: number,
): ResolvedDisplay {
	return {
		settings,
		sequenceWidth,
		sequenceHeight,
		pixelAspectNum: 1,
		pixelAspectDen: 1,
	};
}

export function pixelAspectRatio(resolved: ResolvedDisplay): number {
	const { pixelAspectNum, pixelAspectDen } = resolved;
	if (pixelAspectDen <= 0 || pixelAspectNum <= 0) return 1;
	return pixelAspectNum / pixelAspectDen;
}

/** Effective horizontal stretch for non-square pixels (≥ 0, never NaN). */
export function effectiveWidth(resolved: ResolvedDisplay): number {
	return Math.max(1, resolved.sequenceWidth) * pixelAspectRatio(resolved);
}

/** Sequence aspect ratio after PAR (display aspect, width : height). */
export function sequenceAspect(resolved: ResolvedDisplay): number {
	return effectiveWidth(resolved) / Math.max(1, resolved.sequenceHeight);
}

/**
 * Compute the destination transform of `seq` inside a viewport.
 * `viewportW`/`viewportH` are physical pixels of the surface. Inputs are
 * clamped to ≥ 1 — the math is total.
 */
export function computeDestination(
	viewportW: number,
	viewportH: number,
	seq: ResolvedDisplay,
): ViewportTransform {
	const vw = Math.max(1, viewportW);
	const vh = Math.max(1, viewportH);
	const effW = effectiveWidth(seq);
	const seqH = Math.max(1, seq.sequenceHeight);

	const fitW = vw / effW;
	const fitH = vh / seqH;
	let scale: number;
	switch (seq.settings.mode) {
		case "fit":
			scale = Math.min(fitW, fitH);
			break;
		case "fill":
			scale = Math.max(fitW, fitH);
			break;
		case "actual":
			scale = 1;
			break;
		case "custom": {
			const s = seq.settings.customScale;
			scale = Number.isFinite(s) && s > 0 ? s : 1;
			break;
		}
	}
	if (!Number.isFinite(scale) || scale <= 0) scale = 1;

	const destW = effW * scale;
	const destH = seqH * scale;
	const panX = Number.isFinite(seq.settings.panX) ? seq.settings.panX : 0;
	const panY = Number.isFinite(seq.settings.panY) ? seq.settings.panY : 0;
	const x = ((vw - destW) * 0.5) + panX;
	const y = ((vh - destH) * 0.5) + panY;

	return {
		scale,
		destination: { x, y, width: destW, height: destH },
		uvScale: [destW / vw, destH / vh],
		uvOffset: [x / vw, y / vh],
	};
}

/**
 * Normalized composition coordinates (0..1) of a surface point, or null when
 * outside the destination rectangle.
 */
export function surfaceToSequenceNormalized(
	t: ViewportTransform,
	px: number,
	py: number,
): { x: number; y: number } | null {
	const d = t.destination;
	if (d.width <= 0 || d.height <= 0) return null;
	const nx = (px - d.x) / d.width;
	const ny = (py - d.y) / d.height;
	if (nx < 0 || nx > 1 || ny < 0 || ny > 1) return null;
	return { x: nx, y: ny };
}

/** Surface (physical px) position of a normalized composition point. */
export function sequenceNormalizedToSurface(
	t: ViewportTransform,
	nx: number,
	ny: number,
): { x: number; y: number } {
	const d = t.destination;
	return { x: d.x + nx * d.width, y: d.y + ny * d.height };
}

/**
 * The DOM mirror of the Rust contain-fit used by `use-zoom`: the zoom the
 * monitor needs for a given display mode. `dpr` maps physical pixels to CSS
 * pixels for the actual-pixels mode.
 */
export function displayModeZoom(
	mode: DisplayMode,
	viewportW: number,
	viewportH: number,
	seqW: number,
	seqH: number,
	dpr: number,
): number {
	const effW = Math.max(1, seqW);
	const effH = Math.max(1, seqH);
	const w = Math.max(1, viewportW);
	const h = Math.max(1, viewportH);
	switch (mode) {
		case "fit":
			return Math.min(w / effW, h / effH);
		case "fill":
			return Math.max(w / effW, h / effH);
		case "actual":
			// 1 sequence pixel → 1 physical pixel → `dpr` CSS pixels each.
			return Number.isFinite(dpr) && dpr > 0 ? dpr : 1;
		case "custom":
			return 1;
	}
}

export function isDisplayMode(value: unknown): value is DisplayMode {
	return value === "fit" || value === "fill" || value === "actual" || value === "custom";
}
