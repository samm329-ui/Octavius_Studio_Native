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
 * Frame contract (little-endian) — ORPV v2, see `preview_identity.rs`:
 *
 *   0  4   magic "ORPV"
 *   4  4   version = 2
 *   8  4   width
 *   12 4   height
 *   16 4   flags (bit 0: GPU-generated)
 *   20 4   context_kind (1 Live, 2 PausedStill, 3 CachedPreview, 4 HistoricalVcs)
 *   24 8   context_id
 *   32 8   generation (scoped to the context)
 *   40 8   revision
 *   48 8   sequence (monotonic per attachment)
 *   56 8   timestamp_us
 *   64 8   frame_index (opaque; timebase from the attach binding)
 *   72 …   RGBA8 pixels, width × height × 4
 *
 * v1 frames are parsed for diagnostics but NEVER painted in strict v2 mode.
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
	noteFramePresented as noteFramePresentedToState,
} from "./webgpu-preview-state";
import {
	ORPV_HEADER_LEN,
	ORPV_VERSION,
	evaluateFrame,
	isKnownContextKind,
	noteFramePresented,
	setActiveBinding,
	setHistoricalPreviewContext,
	clearPreviewAuthority,
	type FrameIdentity,
	type PreviewStreamBinding,
} from "./preview-context";
import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
import {
	getHistoricalPreviewSnapshot,
	isHistoricalPreviewActive,
} from "../history/historical-preview";
import {
	noteFrameAdmitted,
	noteDetached,
	noteFrameRejectedStale,
	notePresented as noteDiagnosticsPresented,
	noteReceived,
	noteUploaded,
} from "./playback-diagnostics";
import {
	beginPresentationSample,
	commitPresentationSample,
	notePresentationTraceIncomplete,
} from "./presentation-trace";
import { setPaddingTimingSink } from "./preview-blit-renderers";

const FRAME_MAGIC = 0x5650_524f; // "ORPV" little-endian
const HEADER_LEN = ORPV_HEADER_LEN;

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

interface ParsedFrame {
	w: number;
	h: number;
	pixels: Uint8Array;
	/** null for legacy v1 diagnostics frames, which are never painted. */
	identity: FrameIdentity | null;
	legacy: boolean;
}

/** Parse and validate a frame, or return null — never throws. */
function parseFrame(message: unknown): ParsedFrame | null {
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
		if (bytes.length < 24) return null;
		const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
		if (view.getUint32(0, true) !== FRAME_MAGIC) return null;
		const version = view.getUint32(4, true);
		// Unknown versions fail closed. v1 is parsed for diagnostics only.
		if (version !== ORPV_VERSION && version !== 1) return null;
		const w = view.getUint32(8, true);
		const h = view.getUint32(12, true);
		if (w === 0 || h === 0 || w > 16384 || h > 16384) return null;
		const headerLen = version === ORPV_VERSION ? HEADER_LEN : 20;
		const expected = headerLen + w * h * 4;
		if (bytes.byteLength < expected) return null;
		const pixels = bytes.subarray(headerLen, headerLen + w * h * 4);
		if (version === 1) return { w, h, pixels, identity: null, legacy: true };
		const kind = view.getUint32(20, true);
		if (!isKnownContextKind(kind)) return null;
		const identity: FrameIdentity = {
			kind,
			context_id: Number(view.getBigUint64(24, true)),
			generation: Number(view.getBigUint64(32, true)),
			revision: Number(view.getBigUint64(40, true)),
			sequence: Number(view.getBigUint64(48, true)),
			timestamp_us: Number(view.getBigInt64(56, true)),
			frame_index: Number(view.getBigUint64(64, true)),
		};
		return { w, h, pixels, identity, legacy: false };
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
	const detachHandler = useRef<(() => void) | null>(null);
	/** Guards against a stale retry installing a dead context after a newer init. */
	const initEpoch = useRef(0);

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
			const myEpoch = ++initEpoch.current;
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
				detachHandler.current = () => {
					void internals.invoke("octavius_preview_detach_stream", {});
				};

				const onFrame = (data: unknown) => {
					// Stage D: five distinct timing events, correlated by ORPV identity.
					const receiveUs = performance.now() * 1000;
					const envelope = data as { message?: unknown } | null;
					const parseT0 = performance.now();
					const frame = parseFrame(envelope?.message);
					const parseUs = (performance.now() - parseT0) * 1000;
					const r = rendererRef.current;
					noteReceived();
					if (!r || !frame) return;
					// Strict v2 mode: a v1 frame is diagnostic-only, never painted.
					if (frame.legacy || !frame.identity) return;
					if (!evaluateFrame(frame.identity)) {
						noteFrameRejectedStale();
						return;
					}
					noteFrameAdmitted();
					// Sampling off => null and the remaining Stage D work is skipped.
					const sample = beginPresentationSample(frame.identity, frame.pixels.byteLength, receiveUs);
					if (sample) sample.parse_us = parseUs;
					try {
						let paddingUs = 0;
						setPaddingTimingSink(
							sample
								? (us) => {
										paddingUs = us;
										sample.padding_us = us;
									}
								: null,
						);
						const uploadT0 = performance.now();
						r.upload(frame.w, frame.h, frame.pixels, computeBlitUniforms(canvas, refs.current));
						const uploadUs = (performance.now() - uploadT0) * 1000;
						setPaddingTimingSink(null);
						// writeTexture enqueue excludes the row-padding copy.
						if (sample) sample.enqueue_us = Math.max(0, uploadUs - paddingUs);
						noteUploaded();
						// Liveness advances only after a successful presentation.
						noteFramePresented(frame.identity);
						noteFramePresentedToState();
						noteDiagnosticsPresented();
						// Later rAF observation: a proxy, NOT proof of physical display.
						if (sample) {
							requestAnimationFrame((rafTs) => {
								sample.canvas_raf_observed_us = rafTs * 1000;
								commitPresentationSample(sample);
							});
						}
					} catch (error) {
						setPaddingTimingSink(null);
						if (sample) notePresentationTraceIncomplete();
						setWebGPUPreviewStatus("failed", `upload: ${String(error)}`);
					}
				};
				const callbackId = internals.transformCallback(onFrame);
				frameHandler.current = () => internals.unregisterCallback(callbackId);
				try {
					const binding = await internals.invoke<PreviewStreamBinding>(
						"octavius_preview_attach_stream",
						{ channel: `__CHANNEL__:${callbackId}` },
					);
					// A newer init (StrictMode remount / retry) may have started
					// while this attach was in flight. Its context must win; a
					// stale response fencing the canvas to a dead context would
					// silently freeze the monitor.
					if (myEpoch !== initEpoch.current) {
						internals.unregisterCallback(callbackId);
						return;
					}
					// The attach result is the ONLY active-context authority.
					setActiveBinding(binding);
					// A canvas remount during historical preview must not hand
					// authority back to the live attachment while the banner is
					// still active.
					if (isHistoricalPreviewActive()) {
						const view = getHistoricalPreviewSnapshot();
						if (view) setHistoricalPreviewContext(view.contextId);
					}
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
			// Detach the native channel and drop authority so late frames from
			// this attachment cannot be admitted by a remounted canvas.
			detachHandler.current?.();
			detachHandler.current = null;
			noteDetached();
			clearPreviewAuthority();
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
