import { useCallback, useRef, type Ref } from "react";

export interface PreviewOcclusion {
	x: number;
	y: number;
	width: number;
	height: number;
}

// Only explicitly registered editor surfaces participate. The native child
// receives holes in its window region wherever these surfaces overlap it.
const surfaces = new Set<HTMLElement>();
const listeners = new Set<() => void>();
const notify = () => { for (const listener of listeners) listener(); };

export function previewOcclusionRects(): PreviewOcclusion[] {
	return Array.from(surfaces, (element) => {
		const { x, y, width, height } = element.getBoundingClientRect();
		return { x, y, width, height };
	}).filter((rect) => rect.width > 0 && rect.height > 0).slice(0, 32);
}

export function subscribePreviewOcclusions(listener: () => void): () => void {
	listeners.add(listener);
	return () => { listeners.delete(listener); };
}

/** Register an editor-owned menu, popover or dialog with the native surface. */
export function usePreviewOcclusion<T extends HTMLElement>(enabled = true) {
	const cleanup = useRef<(() => void) | undefined>(undefined);
	return useCallback((element: T | null) => {
		cleanup.current?.();
		cleanup.current = undefined;
		if (!enabled || !element) return;
		surfaces.add(element);
		notify();
		// Transforms and portal placement can move without a resize event.
		let frame = 0;
		let previous = "";
		const track = () => {
			const { x, y, width, height } = element.getBoundingClientRect();
			const next = [x, y, width, height].map((n) => Math.round(n * 100)).join(":");
			if (next !== previous) { previous = next; notify(); }
			frame = requestAnimationFrame(track);
		};
		frame = requestAnimationFrame(track);
		cleanup.current = () => {
			cancelAnimationFrame(frame);
			surfaces.delete(element);
			notify();
		};
	}, [enabled]);
}

export function setPreviewRef<T>(ref: Ref<T> | undefined, value: T | null): void {
	if (typeof ref === "function") ref(value);
	else if (ref) ref.current = value;
}
