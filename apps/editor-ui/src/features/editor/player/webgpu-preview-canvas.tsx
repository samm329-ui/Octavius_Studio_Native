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
 * F-10: between receipt and blit sits a one-frame latest-wins mailbox
 * (`preview-frame-mailbox.ts`): bursts of arrivals coalesce to the newest
 * admitted frame per animation frame instead of uploading every queued
 * frame. Receipt, fetched accounting and the admission gate stay
 * synchronous; the upload+ack leg is deferred and re-gated at delivery.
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
	setPaddingTimingSink,
	type BlitRenderer,
	type ViewportRefs,
} from "./preview-blit-renderers";
import type { DisplayMode } from "./preview-geometry";
import {
	setWebGPUPreviewStatus,
	noteFramePresented as noteFramePresentedToState,
	noteCompositionObsolete,
	noteRequestInvalidated,
	noteMonitorFailed,
	applyNativePresentationVerdict,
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
	type MonitorBindingKey,
} from "./preview-context";
import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
import { notePresentedFrame } from "./native-playhead-anchor";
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
	type PresentationSample,
} from "./presentation-trace";
import {
	createLatestFrameMailbox,
	rafFrameScheduler,
	type LatestFrameMailbox,
} from "./preview-frame-mailbox";

const FRAME_MAGIC = 0x5650_524f; // "ORPV" little-endian
const HEADER_LEN = ORPV_HEADER_LEN;

export interface WebGPUPreviewCanvasProps {
	/** Sequence width/height (the monitor's composition space). */
	sequenceWidth: number;
	sequenceHeight: number;
	/** Sequence pixel aspect (D9); absent = square. */
	pixelAspectNum?: number;
	pixelAspectDen?: number;
	/** Active display mode; the letterbox math is shared with Rust. */
	displayMode: DisplayMode;
	/** Custom-mode zoom applied when mode === "custom". */
	customScale?: number;
	/** className for the canvas element itself. */
	className?: string;
	/** Playhead-independent readiness ping; used for diagnostics. */
	onCanvasReady?: (canvas: HTMLCanvasElement) => void;
	/**
	 * Which monitor this canvas serves. "program" (default) is the Sequence
	 * preview stream; "source" attaches the independent Source Monitor
	 * stream (own binding slot, own attach/ack/fetched commands, own
	 * SourceLive frames). Captured at mount — remount (React key) to switch.
	 */
	stream?: MonitorBindingKey;
}

interface ParsedFrame {
	w: number;
	h: number;
	pixels: Uint8Array;
	/** null for legacy v1 diagnostics frames, which are never painted. */
	identity: FrameIdentity | null;
	legacy: boolean;
}

/** A parsed frame that passed the legacy/null-identity guard. */
type AdmittedFrame = ParsedFrame & { identity: FrameIdentity };

/** One pending presentation: the admitted frame plus its trace sample. */
interface PendingFrame {
	frame: AdmittedFrame;
	sample: PresentationSample | null;
}

/** Retry the same idempotent frame receipt if an IPC response is lost. */
async function acknowledgeFrame<T = unknown>(
	bridge: { invoke<R>(command: string, payload?: unknown): Promise<R> },
	command: string,
	identity: { contextId: number; sequence: number },
): Promise<T> {
	for (let attempt = 0; ; attempt++) {
		let timer: ReturnType<typeof setTimeout> | undefined;
		try {
			return await Promise.race([
				bridge.invoke<T>(command, identity),
				new Promise<never>((_, reject) => {
					timer = setTimeout(() => reject(new Error("Frame acknowledgement timed out")), 2000);
				}),
			]);
		} catch (error) {
			if (attempt >= 2) throw error;
			await new Promise((resolve) => setTimeout(resolve, 100 * (attempt + 1)));
		} finally {
			if (timer !== undefined) clearTimeout(timer);
		}
	}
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
	pixelAspectNum,
	pixelAspectDen,
	displayMode,
	customScale,
	className,
	onCanvasReady,
	stream,
}) => {
	const bindingKey: MonitorBindingKey = stream ?? "program";
	const isProgramStream = bindingKey === "program";
	// The shared preview-status singleton describes the PROGRAM monitor;
	// a source canvas must never overwrite it.
	const notePreviewStatus = (...args: Parameters<typeof setWebGPUPreviewStatus>) => {
		if (isProgramStream) setWebGPUPreviewStatus(...args);
	};
	const canvasRef = useRef<HTMLCanvasElement | null>(null);
	// Display inputs change per render; the painter reads them through refs
	// so the renderer never has to be torn down and rebuilt mid-playback.
	const refs = useRef<ViewportRefs>({
		mode: displayMode,
		customScale: customScale ?? 1,
		sequenceWidth,
		sequenceHeight,
		pixelAspectNum,
		pixelAspectDen,
	});
	refs.current = {
		mode: displayMode,
		customScale: customScale ?? 1,
		sequenceWidth,
		sequenceHeight,
		pixelAspectNum,
		pixelAspectDen,
	};
	const rendererRef = useRef<BlitRenderer | null>(null);
	const frameHandler = useRef<(() => void) | null>(null);
	const detachHandler = useRef<(() => void) | null>(null);
	// R12: the context this canvas owns. Detach must target it, not whatever
	// stream happens to be attached when the component unmounts.
	const boundContextId = useRef<number | null>(null);
	// The exact identity of the last frame this canvas uploaded. An ack
	// verdict is applied only while it still names this frame; a late ack
	// for a superseded frame must never overwrite the current verdict.
	const latestPresentedIdentity = useRef<FrameIdentity | null>(null);
	/** Guards against a stale retry installing a dead context after a newer init. */
	const initEpoch = useRef(0);

	useEffect(() => {
		const canvas = canvasRef.current;
		if (!canvas) return;

		if (!isNativeShell()) {
			notePreviewStatus("idle", "The preview is available in the desktop app");
			return;
		}

		let cancelled = false;
		// F-10: the one-frame mailbox for this mount (created in init once
		// the renderer and IPC bridge exist; cleared in cleanup below).
		let frameMailbox: LatestFrameMailbox<PendingFrame> | null = null;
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
							notePreviewStatus("failed", `WebGPU device lost: ${message}`);
						});
					} catch (error) {
						console.warn("[webgpu-preview] WebGPU unavailable, using WebGL2:", error);
						renderer = null;
					}
				}
				if (!renderer && !cancelled) {
					try {
						renderer = createWebGL2Renderer(canvas, (message) => {
							notePreviewStatus("failed", message);
						});
					} catch (error) {
						console.error("[webgpu-preview] WebGL2 unavailable:", error);
						renderer = null;
					}
				}
				if (cancelled) return;
				if (!renderer) {
					notePreviewStatus(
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
					notePreviewStatus("failed", "Tauri bridge unavailable");
					return;
				}
				detachHandler.current = () => {
					if (bindingKey === "source") {
						void internals.invoke("octavius_source_detach_stream", {
							contextId: boundContextId.current ?? undefined,
						});
					} else {
						void internals.invoke("octavius_preview_detach_stream", {
							contextId: boundContextId.current ?? undefined,
						});
					}
				};

				// F-10: one-frame latest-wins mailbox between channel receipt
				// and GPU upload. Receipt (parse, fetched accounting, admission
				// gate) stays synchronous in onFrame below; only the upload+ack
				// presentation leg runs here, at the next animation frame. A
				// burst of arrivals while the main thread is busy therefore
				// costs one upload and one ack — for the newest frame only —
				// instead of one per queued frame. Pending work is bounded by
				// construction: at most one frame, ever. The Rust producer's
				// own newest-wins ring and in-flight byte bound are unchanged.
				const mailboxRenderer = renderer;
				frameMailbox = createLatestFrameMailbox<PendingFrame>({
					schedule: rafFrameScheduler,
					onSuperseded: (item) => {
						// A superseded frame is never presented; close its
						// trace sample as incomplete (diagnostics only).
						if (item.sample) notePresentationTraceIncomplete();
					},
					onDeliver: (item) => {
						if (cancelled) return;
						const r = rendererRef.current;
						const frame = item.frame;
						const sample = item.sample;
						if (!r || r !== mailboxRenderer) {
							if (sample) notePresentationTraceIncomplete();
							return;
						}
						// Generation/session fence RE-checked at presentation:
						// authority may have moved (detach, historical switch,
						// newer binding) while this frame sat pending. A frame
						// that no longer passes is dropped, never painted.
						if (!evaluateFrame(frame.identity, bindingKey)) {
							noteFrameRejectedStale();
							if (sample) notePresentationTraceIncomplete();
							return;
						}
						try {
							// PRA-12: restore the padding/upload timing sink around
							// the actual upload execution (null when not sampling,
							// so the hot path stays one null check).
							setPaddingTimingSink(
								sample
									? (us) => {
											sample.padding_us = us;
										}
									: null,
							);
							const uploadT0 = sample ? performance.now() : 0;
							r.upload(frame.w, frame.h, frame.pixels, computeBlitUniforms(canvas, refs.current));
							setPaddingTimingSink(null);
							if (sample) sample.enqueue_us = (performance.now() - uploadT0) * 1000;
							noteUploaded();
							// Liveness advances only after a successful presentation.
							// Record the presented identity BEFORE the ack is
							// issued so its verdict can be fenced against it.
							latestPresentedIdentity.current = frame.identity;
							noteFramePresented(frame.identity, bindingKey);
							notePresentedFrame(frame.identity.timestamp_us);
							if (isProgramStream) noteFramePresentedToState(frame.identity.frame_index);
							noteDiagnosticsPresented();
							// Phase 5: acknowledge ONLY after a successful upload,
							// carrying the exact (context_id, sequence) pair. Unknown,
							// duplicate or expired acks are harmless natively.
							// Track B diagnostics: time the existing invoke (no new
							// call) into the trace sample when sampling.
							if (bindingKey === "source") {
							void acknowledgeFrame(internals, "octavius_source_ack", {
									contextId: frame.identity.context_id,
									sequence: frame.identity.sequence,
							}).catch((error) => {
								if (!cancelled) noteMonitorFailed(`source upload acknowledgement: ${String(error)}`);
							});
							} else {
							const ackT0 = sample ? performance.now() : 0;
							void acknowledgeFrame<{
									outcome?: string;
									valid_for_current_asset: boolean;
									valid_for_current_request: boolean;
									monitor_presentation:
										| "never-received"
										| "waiting"
										| "displaying"
										| "obsolete"
										| "failed";
								}>(internals, "octavius_preview_ack", {
									contextId: frame.identity.context_id,
									sequence: frame.identity.sequence,
								})
								.then((verdict) => {
									if (sample) sample.ack_rtt_us = (performance.now() - ackT0) * 1000;
									// Stale-response fence: a late verdict for a
									// superseded, cancelled or replaced frame must
									// not overwrite the current monitor state.
									// The native sidecar resolves the exact wire
									// pair to its domain-fenced composition; this
									// check mirrors it against the last frame
									// actually presented by this canvas.
									if (cancelled) return;
									const latest = latestPresentedIdentity.current;
									if (
										!latest ||
										latest.kind !== frame.identity.kind ||
										latest.context_id !== frame.identity.context_id ||
										latest.sequence !== frame.identity.sequence ||
										latest.generation !== frame.identity.generation ||
										latest.revision !== frame.identity.revision
									) {
										return;
									}
									// A duplicate ack carries no new native
									// verdict; applying it would erase the
									// validity confirmed by the first response.
									if (verdict.outcome === "duplicate") return;
									if (isProgramStream) applyNativePresentationVerdict(verdict);
								})
								.catch((error) => {
									if (sample) sample.ack_rtt_us = (performance.now() - ackT0) * 1000;
									if (!cancelled) noteMonitorFailed(`upload acknowledgement: ${String(error)}`);
								});
							}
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
							notePreviewStatus("failed", `upload: ${String(error)}`);
							noteMonitorFailed(`upload: ${String(error)}`);
						}
					},
				});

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
					// Fetch-receipt accounting: release the Rust in-flight
					// budget for this payload now (fetch completed), even if
					// admission below rejects it. The upload ack after a
					// successful present stays the presentation verdict.
					if (bindingKey === "source") {
						void acknowledgeFrame(internals, "octavius_source_fetched", {
								contextId: frame.identity.context_id,
								sequence: frame.identity.sequence,
							})
							.catch((error) => {
								if (!cancelled) noteMonitorFailed(`source fetch acknowledgement: ${String(error)}`);
							});
					} else {
						void acknowledgeFrame(internals, "octavius_preview_fetched", {
								contextId: frame.identity.context_id,
								sequence: frame.identity.sequence,
							})
							.catch((error) => {
								if (!cancelled) noteMonitorFailed(`fetch acknowledgement: ${String(error)}`);
							});
					}
					if (!evaluateFrame(frame.identity, bindingKey)) {
						noteFrameRejectedStale();
						return;
					}
					noteFrameAdmitted();
					// Sampling off => null and the remaining Stage D work is skipped.
					const sample = beginPresentationSample(frame.identity, frame.pixels.byteLength, receiveUs);
					if (sample) sample.parse_us = parseUs;
					// F-10: hand the admitted frame to the mailbox. The
					// upload+ack presentation leg runs in the mailbox's
					// onDeliver at the next animation frame (above), which
					// re-checks the admission gate before painting. The
					// pixels view retains this message's buffer until then —
					// at most one frame is ever retained. A superseded frame
					// is never uploaded or acked; its fetched accounting
					// already fired above, at receipt.
					const identity = frame.identity;
					frameMailbox?.offer({
						frame: { w: frame.w, h: frame.h, pixels: frame.pixels, legacy: frame.legacy, identity },
						sample,
					});
				};
				const callbackId = internals.transformCallback(onFrame);
				frameHandler.current = () => internals.unregisterCallback(callbackId);
				try {
					const binding = await (bindingKey === "source"
						? internals.invoke<PreviewStreamBinding>("octavius_source_attach_stream", {
								channel: `__CHANNEL__:${callbackId}`,
							})
						: internals.invoke<PreviewStreamBinding>(
								"octavius_preview_attach_stream",
								{ channel: `__CHANNEL__:${callbackId}` },
							));
					// A newer init (StrictMode remount / retry) may have started
					// while this attach was in flight. Its context must win; a
					// stale response fencing the canvas to a dead context would
					// silently freeze the monitor.
					if (myEpoch !== initEpoch.current) {
						internals.unregisterCallback(callbackId);
						return;
					}
					// The attach result is the ONLY active-context authority.
					setActiveBinding(binding, bindingKey);
					// A new attachment is a new presentation domain: verdicts
					// for frames presented under the previous context are stale.
					latestPresentedIdentity.current = null;
					boundContextId.current = binding.context_id;
					// Phase 5: a new composition context changes the expected
					// structure; previously painted pixels are retained but are
					// OBSOLETE until a frame of the new composition is accepted.
					if (isProgramStream) noteCompositionObsolete();
					// A canvas remount during historical preview must not hand
					// authority back to the live attachment while the banner is
					// still active.
					if (isProgramStream && isHistoricalPreviewActive()) {
						const view = getHistoricalPreviewSnapshot();
						if (view) setHistoricalPreviewContext(view.contextId);
					}
					notePreviewStatus("waiting");
				} catch (error) {
					console.error("[webgpu-preview] attach stream failed:", error);
					notePreviewStatus(
						"failed",
						`attach stream failed: ${String(error)}`,
					);
					return;
				}

				onCanvasReady?.(canvas);
			} catch (error) {
				console.error("[webgpu-preview] init failed:", error);
				notePreviewStatus(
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
			// F-10: drop any mailbox-pending frame and cancel its scheduled
			// delivery so nothing uploads into the destroyed renderer. The
			// cancelled flag above is the second fence; the dropped frame's
			// trace sample (if any) closes as incomplete.
			const droppedPending = frameMailbox?.clear() ?? null;
			if (droppedPending?.sample) notePresentationTraceIncomplete();
			frameMailbox = null;
			// Detach the native channel and drop authority so late frames from
			// this attachment cannot be admitted by a remounted canvas.
			detachHandler.current?.();
			boundContextId.current = null;
			latestPresentedIdentity.current = null;
			detachHandler.current = null;
			noteDetached();
			clearPreviewAuthority(bindingKey);
			rendererRef.current?.destroy();
			rendererRef.current = null;
			void initPromise;
		};
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, []);

	// Repaint when the display mode changes (letterbox without a new frame).
	// Zoom is a CSS transform on the monitor, so the transformed box — and the
	// backing store — changes without a ResizeObserver content-box event.
	useEffect(() => {
		const canvas = canvasRef.current;
		const r = rendererRef.current;
		if (!canvas || !r) return;
		r.resize();
		r.redraw(computeBlitUniforms(canvas, refs.current));
	}, [displayMode, customScale, sequenceWidth, sequenceHeight, pixelAspectNum, pixelAspectDen]);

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
