/**
 * player/native-preview-surface-host.ts
 *
 * Client half of the preview-only native presentation path.
 *
 * ACTIVATION AUTHORITY IS RUST. Native presentation is on by default; the
 * environment variable `OCTAVIUS_NATIVE_PREVIEW_SURFACE=0|false` is the
 * explicit opt-out read by the shell. React queries
 * `octavius_preview_surface_status` and follows the
 * `octavius://preview-surface-state` event; there is deliberately no
 * second client-side flag (review P0-3 — two switches can disagree).
 *
 * The hook also reports the monitor rectangle to native, mirroring the
 * browser-agent's `embedded-surface.ts` geometry protocol.
 */

import { useEffect, useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { listenNativeEvent } from "../bridge/native-event-bridge";
import { invokeNative } from "../bridge/native-invoke";
import { previewOcclusionRects, subscribePreviewOcclusions } from "./native-preview-occlusion";

/** Mirrors Rust `PreviewSurfaceStatus` (serde camelCase). */
export interface NativeSurfaceStatus {
	optedIn: boolean;
	active: boolean;
	detail: string | null;
}

const OFF: NativeSurfaceStatus = { optedIn: false, active: false, detail: null };
const STATE_EVENT = "octavius://preview-surface-state";

let current: NativeSurfaceStatus = OFF;
let started = false;
const listeners = new Set<() => void>();

function publish(next: NativeSurfaceStatus): void {
	if (
		next.optedIn === current.optedIn &&
		next.active === current.active &&
		next.detail === current.detail
	) {
		return;
	}
	current = next;
	for (const listener of listeners) listener();
}

function bootstrap(): void {
	if (started || typeof window === "undefined") return;
	started = true;
	listenNativeEvent<NativeSurfaceStatus>(STATE_EVENT, (payload) => {
		if (payload && typeof payload.optedIn === "boolean") publish(payload);
	});
	const pending = invokeNative<NativeSurfaceStatus>("octavius_preview_surface_status");
	if (pending) {
		void pending.then(
			(status) => {
				if (status) publish(status);
			},
			() => {
				/* status is best-effort; the WebView path remains authoritative */
			},
		);
	}
}

function subscribe(listener: () => void): () => void {
	listeners.add(listener);
	bootstrap();
	return () => {
		listeners.delete(listener);
	};
}

const snapshot = (): NativeSurfaceStatus => current;

/** Read the one authoritative Rust-owned activation record. */
export function useNativeSurfaceStatus(): NativeSurfaceStatus {
	return useSyncExternalStore(subscribe, snapshot, snapshot);
}

/** True when a native swapchain is actually presenting the monitor. */
export function useNativeSurfaceActive(): boolean {
	return useSyncExternalStore(subscribe, snapshot, snapshot).active;
}

/** Test-only snapshot getter. */
export function nativeSurfaceStatusSnapshot(): NativeSurfaceStatus {
	return current;
}

/**
 * Attach the child window when opted in, then report its rectangle on every
 * layout/DPI change. Detaches on unmount so a reload never leaves an orphan
 * HWND above the editor.
 *
 * `presenting` is the DOM-compositing gate, not an activation switch: when an
 * editor overlay needs the WebView above the footage, the shell hides this
 * child and routes presentation through the WebGPU canvas. The presenter and
 * HWND stay attached, so resuming native playback costs a visibility flip, not
 * a swapchain rebuild. Activation authority remains in Rust.
 */
export function useNativeSurfaceGeometry(
	hostRef: React.RefObject<HTMLElement | null>,
	enabled: boolean,
	presenting = true,
	onReady?: () => void,
	clipRef?: React.RefObject<HTMLElement | null>,
	layoutScale?: number,
): void {
	const onReadyRef = useRef(onReady);
	onReadyRef.current = onReady;
	const lastRef = useRef<string>("");
	const reportRef = useRef<((force: boolean) => void) | null>(null);
	const presentingRef = useRef(presenting);
	presentingRef.current = presenting;

	useEffect(() => {
		if (!enabled || typeof window === "undefined") return;
		let disposed = false;
		let surfaceAttached = false;
		let readyNotified = false;
		let boundsInFlight = false;
		let boundsPending = false;
		let lastSize = "";
		let refreshTimer: number | undefined;

		const proofDone = { value: false };

		const report = (force: boolean) => {
			const element = hostRef.current;
			if (!element) return;
			const rect = element.getBoundingClientRect();
			const dpr = Math.min(window.devicePixelRatio || 1, 2);
			const values = [
				Math.round(rect.x * 100) / 100,
				Math.round(rect.y * 100) / 100,
				Math.round(rect.width * 100) / 100,
				Math.round(rect.height * 100) / 100,
				Math.round(dpr * 100) / 100,
			];
			const occlusions = previewOcclusionRects().filter((r) =>
				r.x < rect.right && r.x + r.width > rect.left &&
				r.y < rect.bottom && r.y + r.height > rect.top
			);
			const clipRect = clipRef?.current?.getBoundingClientRect();
			const clip = clipRect ? {
				x: clipRect.x, y: clipRect.y, width: clipRect.width, height: clipRect.height,
			} : null;
			const key = values.join(":") + JSON.stringify([occlusions, clip]);
			if (!force && key === lastRef.current) return;
			// Native placement must observe the latest layout in order, including
			// changes made while a portal is opening or closing.
			if (boundsInFlight) { boundsPending = true; return; }
			lastRef.current = key;
			const bounds = invokeNative<unknown>("octavius_preview_surface_set_bounds", {
				x: values[0],
				y: values[1],
				width: values[2],
				height: values[3],
				occlusions,
				clip,
			});
			if (bounds) {
				boundsInFlight = true;
				void bounds.then(() => {
					if (disposed) return;
					const size = values.slice(2).join(":");
					if (surfaceAttached && presentingRef.current && (!readyNotified || size !== lastSize)) {
						readyNotified = true;
						lastSize = size;
						window.clearTimeout(refreshTimer);
						// Reconfiguring a swapchain discards its previous image.
						// Request a fresh paused frame once the new size settles.
						refreshTimer = window.setTimeout(() => {
							if (!disposed && presentingRef.current) onReadyRef.current?.();
						}, 100);
					}
					if (proofDone.value) return;
					proofDone.value = true;
					// Geometry proof is deliberately separate from placement: it
					// asks Windows where the child actually went.
					void invokeNative<unknown>("octavius_preview_surface_geometry_proof", {
						x: values[0],
						y: values[1],
						width: values[2],
						height: values[3],
					})?.catch(() => {});
				}, (error) => {
					lastRef.current = "";
					console.warn("[octavius] native preview placement unavailable", error);
				}).finally(() => {
					boundsInFlight = false;
					if (boundsPending && !disposed) {
						boundsPending = false;
						report(false);
					}
				});
			}
		};
		reportRef.current = report;

		const attached = invokeNative<unknown>("octavius_preview_surface_attach");
		if (attached) {
			void attached
				.then(() => {
					if (disposed) return;
					surfaceAttached = true;
					// Sync the current DOM gate before geometry can create a
					// presenter; a paused editor overlay needs the WebView path
					// from the very first frame.
					const visible = invokeNative<unknown>(
						"octavius_preview_surface_set_visible",
						{ visible: presentingRef.current },
					);
					if (visible) {
						void visible.then(() => {
							if (!disposed) report(true);
						});
					} else {
						report(true);
					}
				})
				.catch(() => {
					/* fail-closed: Rust stays on the WebView path */
				});
		}

		const observer = new ResizeObserver(() => report(false));
		if (hostRef.current) observer.observe(hostRef.current);
		if (clipRef?.current) observer.observe(clipRef.current);
		const onWindowChange = () => report(false);
		const unsubscribeOcclusions = subscribePreviewOcclusions(onWindowChange);
		window.addEventListener("editor-panel-layout", onWindowChange);
		window.addEventListener("resize", onWindowChange);
		window.addEventListener("scroll", onWindowChange, true);
		const dpi = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
		dpi.addEventListener("change", onWindowChange);
		// A heartbeat catches geometry changes the observers cannot see (e.g. a
		// flex sibling resizing without changing this element's content box).
		const heartbeat = window.setInterval(() => report(false), 500);

		return () => {
			disposed = true;
			reportRef.current = null;
			window.clearTimeout(refreshTimer);
			window.clearInterval(heartbeat);
			observer.disconnect();
			unsubscribeOcclusions();
			window.removeEventListener("editor-panel-layout", onWindowChange);
			window.removeEventListener("resize", onWindowChange);
			window.removeEventListener("scroll", onWindowChange, true);
			dpi.removeEventListener("change", onWindowChange);
			const hidden = invokeNative<unknown>("octavius_preview_surface_set_visible", {
				visible: false,
			});
			if (hidden) {
				void hidden.then(() => {
					void invokeNative<unknown>("octavius_preview_surface_detach");
				});
			} else {
				void invokeNative<unknown>("octavius_preview_surface_detach");
			}
		};
	}, [enabled, hostRef, clipRef]);

	useLayoutEffect(() => {
		// CSS transforms change the measured rectangle without notifying
		// ResizeObserver. Report the new zoom before the next paint.
		reportRef.current?.(false);
	}, [layoutScale]);

	useLayoutEffect(() => {
		if (!enabled || typeof window === "undefined") return;
		// Ownership flip only. The attach effect owns create/destroy; this
		// hides or reveals the existing child without rebuilding its surface.
		const visible = invokeNative<unknown>("octavius_preview_surface_set_visible", {
			visible: presenting,
		});
		if (presenting && visible) void visible.then(() => onReadyRef.current?.());
	}, [enabled, presenting]);
}
