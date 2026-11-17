/**
 * player/preview-quality.ts
 *
 * Adaptive preview-resolution policy for the Program Monitor.
 *
 * WHY THIS EXISTS
 * ---------------
 * The monitor's delivered frame size used to be `sequence × zoom × dpr` with
 * only a 3840px hard cap. In a COMPACT monitor the zoom is small and the
 * delivered frame is cheap; expanded, the zoom grows past 1.0 and the shell
 * was asked to render, read back, ship and upload a frame FAR larger than
 * the sequence has pixels (a 1280×720 sequence could demand a 3840×2160
 * transport frame — 33 MB per frame over IPC at 30 fps). That, not any
 * paint-side cost, was the expanded-mode lag.
 *
 * The policy caps the DELIVERED frame (the transport resolution Rust renders
 * into and streams over IPC) — never the sequence, the timeline frame rate,
 * or export quality. Compact and expanded modes ride the same canvas and the
 * same frame stream; only the requested transport size differs.
 *
 * MODES (device pixels, longest edge)
 * -----------------------------------
 *   Performance — 960px.  Decode/composite/readback/upload all stay cheap;
 *                         for machines under load or just monitoring playback.
 *   Balanced    — 1280px. The default: sharp for interaction, affordable to
 *                         composite and stream at 30/60 fps.
 *   Quality     — 1920px. Full 1080p-class delivery.
 *   Full        — no quality cap (the historical 3840px hard cap still
 *                 applies). Export-pixel-faithful delivery for inspection.
 *
 * Capacity: the Rust render governor additionally scales the INTERNAL raster
 * down under sustained load regardless of mode; it never upscales past the
 * transport size requested here. Changing modes never touches sequence
 * dimensions — export is unaffected by construction.
 */

export type PreviewQualityMode = "performance" | "balanced" | "quality" | "full";

/** Device-pixel longest-edge cap per mode. `null` = no quality cap. */
export const PREVIEW_QUALITY_CAPS: Record<PreviewQualityMode, number | null> = {
	performance: 960,
	balanced: 1280,
	quality: 1920,
	full: null,
};

export const PREVIEW_QUALITY_MODES: ReadonlyArray<{
	id: PreviewQualityMode;
	label: string;
	title: string;
}> = [
	{
		id: "performance",
		label: "Perf",
		title:
			"Performance — cap the delivered frame at 960px. Cheapest decode, composite and stream; for playback on loaded machines.",
	},
	{
		id: "balanced",
		label: "Balanced",
		title:
			"Balanced — cap the delivered frame at 1280px. Sharp interaction at 30/60 fps. Default.",
	},
	{
		id: "quality",
		label: "Quality",
		title:
			"Quality — cap the delivered frame at 1920px (1080p-class delivery).",
	},
	{
		id: "full",
		label: "Full",
		title:
			"Full resolution — no quality cap (3840px transport ceiling). Heaviest; for pixel-faithful inspection. Never changes export quality.",
	},
];

export const DEFAULT_PREVIEW_QUALITY: PreviewQualityMode = "balanced";

const STORAGE_KEY = "octavius.preview.quality";

function isMode(value: unknown): value is PreviewQualityMode {
	return (
		value === "performance" ||
		value === "balanced" ||
		value === "quality" ||
		value === "full"
	);
}

function readStored(): PreviewQualityMode {
	try {
		const raw =
			typeof window !== "undefined" ? window.localStorage.getItem(STORAGE_KEY) : null;
		return isMode(raw) ? raw : DEFAULT_PREVIEW_QUALITY;
	} catch {
		return DEFAULT_PREVIEW_QUALITY;
	}
}

let current: PreviewQualityMode = readStored();
const listeners = new Set<() => void>();

/** Current preview-quality mode. */
export function getPreviewQuality(): PreviewQualityMode {
	return current;
}

/** Persist and publish a new mode. No-op when unchanged. */
export function setPreviewQuality(mode: PreviewQualityMode): void {
	if (mode === current) return;
	current = mode;
	try {
		window.localStorage.setItem(STORAGE_KEY, mode);
	} catch {
		/* storage unavailable (private mode) — the in-memory choice still holds */
	}
	for (const listener of listeners) listener();
}

/** Subscribe to mode changes (for useSyncExternalStore). */
export function subscribePreviewQuality(listener: () => void): () => void {
	listeners.add(listener);
	return () => {
		listeners.delete(listener);
	};
}

/** Test seam: reset to the default without a window. */
export function resetPreviewQualityForTests(): void {
	current = DEFAULT_PREVIEW_QUALITY;
	listeners.clear();
}

/**
 * Scale a viewport-need size down to the mode cap, preserving aspect ratio.
 * Sizes at or below the cap pass through untouched. Pure — used by the
 * surface before asking the shell to render.
 */
export function applyPreviewQualityCap(
	width: number,
	height: number,
	mode: PreviewQualityMode,
): { width: number; height: number } {
	const long = Math.max(width, height);
	if (!Number.isFinite(long) || long <= 0) {
		return { width: Math.max(1, Math.round(width) || 1), height: Math.max(1, Math.round(height) || 1) };
	}
	const cap = PREVIEW_QUALITY_CAPS[mode];
	if (cap === null || long <= cap) {
		return { width: Math.max(1, Math.round(width)), height: Math.max(1, Math.round(height)) };
	}
	const k = cap / long;
	return {
		width: Math.max(1, Math.round(width * k)),
		height: Math.max(1, Math.round(height * k)),
	};
}
