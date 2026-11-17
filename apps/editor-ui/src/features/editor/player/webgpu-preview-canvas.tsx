"use client";

/**
 * player/webgpu-preview-canvas.tsx
 *
 * The Program Monitor's one and only pixel surface on the desktop native
 * shell: an ordinary HTML <canvas>. Rust owns decode → evaluation →
 * composition → frame generation; this component paints what the shell
 * hands it:
 *
 *   Rust `FrameStream`
 *     → Tauri IPC channel (`octavius_preview_attach_stream`)
 *     → this canvas → GPU blit
 *
 * The canvas lives INSIDE the React monitor, so CSS transforms (Genie/zoom),
 * rounded corners, stacking, modals, pointer hit-testing and overlays all
 * compose with it exactly as they do with any other DOM node. No native
 * child window, swapchain or coordinate-syncing hacks exist anywhere in
 * this path.
 *
 * Backend selection happens once at mount: WebGPU if a hardware-backed
 * device survives the self-test (see `probeWebGPU`), otherwise the WebGL2
 * backend — the identical blit, in ESSL — so the monitor always paints.
 *
 * Frame contract (little-endian) — see `frame_stream.rs`:
 *
 *   0  4   magic "ORPV"
 *   4  4   version = 1
 *   8  4   width
 *   12 4   height
 *   16 4   flags (bit 0: GPU-generated)
 *   20 …   RGBA8 pixels, width × height × 4
 */

import React, { useEffect, useRef } from "react";
import {
	computeBlitUniforms,
	createWebGL2Renderer,
	createWebGPURenderer,
	probeWebGPU,
	type BlitRenderer,
	type ViewportRefs,
} from "./preview-blit-renderers";
import type { DisplayMode } from "./preview-geometry";
import {
	setWebGPUPreviewStatus,
	noteFramePresented,
} from "./webgpu-preview-state";
import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";

const FRAME_MAGIC = 0x5650_524f; // "ORPV" little-endian
const FRAME_VERSION = 1;
const HEADER_LEN = 20;

export interface WebGPUPreviewCanvasProps {
	/** Sequence width/height (the monitor's composition space). */
	sequenceWidth: number;
	sequenceHeight: number;
	/** Active display mode; the letterbox math is shared with Rust. */
	displayMode: DisplayMode;
	/** Custom-mode zoom applied when mode === "custom". */
	customScale?: number;
	/** className for the canvas element itself. */
	className?: string;
	/** Playhead-independent readiness ping; used for diagnostics. */
	onCanvasReady?: (canvas: HTMLCanvasElement) => void;
}

/** Parse and validate a frame, or return null — never throws. */
function parseFrame(message: unknown): { w: number; h: number; pixels: Uint8Array } | null {
	try {
		let bytes: Uint8Array;
		if (message instanceof ArrayBuffer) {
			bytes = new Uint8Array(message);
		} else if (ArrayBuffer.isView(message)) {
			bytes = new Uint8Array(message.buffer, message.byteOffset, message.byteLength);
		} else if (Array.isArray(message)) {
			bytes = Uint8Array.from(message as number[]);
		} else {
			return null;
		}
		if (bytes.length < HEADER_LEN + 4) return null;
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		if (view.getUint32(0, true) !== FRAME_MAGIC) return null;
		if (view.getUint32(4, true) !== FRAME_VERSION) return null;
		const w = view.getUint32(8, true);
		const h = view.getUint32(12, true);
		if (w === 0 || h === 0 || w > 16384 || h > 16384) return null;
		const expected = HEADER_LEN + w * h * 4;
		if (bytes.byteLength < expected) return null;
		return { w, h, pixels: bytes.subarray(HEADER_LEN, HEADER_LEN + w * h * 4) };
	} catch {
		return null;
	}
}

const WebGPUPreviewCanvas: React.FC<WebGPUPreviewCanvasProps> = ({
	sequenceWidth,
	sequenceHeight,
	displayMode,
	customScale,
	className,
	onCanvasReady,
}) => {
	const canvasRef = useRef<HTMLCanvasElement | null>(null);
	// Display inputs change per render; the painter reads them through refs
	// so the renderer never has to be torn down and rebuilt mid-playback.
	const refs = useRef<ViewportRefs>({
		mode: displayMode,
		customScale: customScale ?? 1,
		sequenceWidth,
		sequenceHeight,
	});
	refs.current = {
		mode: displayMode,
		customScale: customScale ?? 1,
		sequenceWidth,
		sequenceHeight,
	};
	const rendererRef = useRef<BlitRenderer | null>(null);
	const frameHandler = useRef<(() => void) | null>(null);

	useEffect(() => {
		const canvas = canvasRef.current;
		if (!canvas) return;

		if (!isNativeShell()) {
			setWebGPUPreviewStatus("idle", "The preview is available in the desktop app");
			return;
		}

		let cancelled = false;
		let renderer: BlitRenderer | null = null;
		let retry: ReturnType<typeof setInterval> | null = null;
		let resizeObserver: ResizeObserver | null = null;

		const init = async (): Promise<void> => {
			try {
				// ---- pick the backend: probe WebGPU, else WebGL2 ----
				const gpu = (navigator as Navigator & { gpu?: GPU }).gpu;
				if (gpu && (await probeWebGPU())) {
					try {
						renderer = await createWebGPURenderer(canvas, (message) => {
							setWebGPUPreviewStatus("failed", `WebGPU device lost: ${message}`);
						});
					} catch (error) {
						console.warn("[webgpu-preview] WebGPU unavailable, using WebGL2:", error);
						renderer = null;
					}
				}
				if (!renderer && !cancelled) {
					try {
						renderer = createWebGL2Renderer(canvas, (message) => {
							setWebGPUPreviewStatus("failed", message);
						});
					} catch (error) {
						console.error("[webgpu-preview] WebGL2 unavailable:", error);
						renderer = null;
					}
				}
				if (cancelled) return;
				if (!renderer) {
					setWebGPUPreviewStatus(
						"failed",
						"No GPU backend for the preview: WebGPU is not executing on this driver and WebGL2 is unavailable.",
					);
					return;
				}
				rendererRef.current = renderer;
				renderer.resize();

				resizeObserver = new ResizeObserver(() => {
					renderer?.resize();
					const r = rendererRef.current;
					if (r) r.redraw(computeBlitUniforms(canvas, refs.current));
				});
				resizeObserver.observe(canvas);

				// ---- frame stream: the one preview pipeline, end to end ----
				const internals = (
					window as unknown as {
						__TAURI_INTERNALS__?: {
							invoke: <T>(cmd: string, payload?: unknown) => Promise<T>;
							transformCallback: (cb: (data: unknown) => void) => number;
							unregisterCallback: (id: number) => void;
						};
					}
				).__TAURI_INTERNALS__;
				if (!internals) {
					setWebGPUPreviewStatus("failed", "Tauri bridge unavailable");
					return;
				}

				const onFrame = (data: unknown) => {
					const envelope = data as { message?: unknown } | null;
					const frame = parseFrame(envelope?.message);
					const r = rendererRef.current;
					if (!r || !frame) return;
					try {
						r.upload(frame.w, frame.h, frame.pixels, computeBlitUniforms(canvas, refs.current));
						noteFramePresented();
					} catch (error) {
						setWebGPUPreviewStatus("failed", `upload: ${String(error)}`);
					}
				};
				const callbackId = internals.transformCallback(onFrame);
				frameHandler.current = () => internals.unregisterCallback(callbackId);
				try {
					await internals.invoke("octavius_preview_attach_stream", {
						channel: `__CHANNEL__:${callbackId}`,
					});
					setWebGPUPreviewStatus("waiting");
				} catch (error) {
					console.error("[webgpu-preview] attach stream failed:", error);
					setWebGPUPreviewStatus(
						"failed",
						`attach stream failed: ${String(error)}`,
					);
					return;
				}

				onCanvasReady?.(canvas);
			} catch (error) {
				console.error("[webgpu-preview] init failed:", error);
				setWebGPUPreviewStatus(
					"failed",
					`Initialisation failed: ${String(error)}`,
				);
				if (!retry) {
					// The GPU may just be busy at boot; a couple of retries are honest.
					let attempts = 0;
					retry = setInterval(() => {
						attempts += 1;
						if (attempts > 5 || cancelled) {
							if (retry) clearInterval(retry);
							retry = null;
							return;
						}
						void init();
					}, 1500);
				}
			}
		};

		const initPromise = init();

		return () => {
			cancelled = true;
			if (retry) clearInterval(retry);
			resizeObserver?.disconnect();
			frameHandler.current?.();
			frameHandler.current = null;
			rendererRef.current?.destroy();
			rendererRef.current = null;
			void initPromise;
		};
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, []);

	// Repaint when the display mode changes (letterbox without a new frame).
	useEffect(() => {
		const canvas = canvasRef.current;
		const r = rendererRef.current;
		if (!canvas || !r) return;
		r.redraw(computeBlitUniforms(canvas, refs.current));
	}, [displayMode, customScale, sequenceWidth, sequenceHeight]);

	return (
		<canvas
			ref={canvasRef}
			className={className}
			style={{
				position: "absolute",
				inset: 0,
				width: "100%",
				height: "100%",
				display: "block",
			}}
		/>
	);
};

export default WebGPUPreviewCanvas;
