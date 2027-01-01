import { engineStore, setPlayhead } from "@/features/editor/engine";
/**
 * Frame capture + vision queue.
 *
 * inspect_frame seeks the playhead, waits for the native pipeline to deliver a
 * NEW frame for that position, then rasterizes the delivered RGBA frame.
 *
 * Phase 1: the native delivered frame IS the composition the user sees, so it
 * wins over DOM serialization whenever the shell has delivered one.
 * Phase 4/5: the Remotion composition DOM left the monitor, so the
 * html-to-image / <video> fallback paths were deleted along with it. Off-shell
 * there is nothing to capture and the caller gets an explicit message.
 *
 * Captured frames land in the vision queue; the chat harness (use-agent-chat)
 * drains it as user messages with image parts so the model can SEE the frame.
 */
import { create } from "zustand";
import { hasVisionCapability } from "./model-capabilities";
import {
	readLatestNativeFrame,
	frameToImageData,
	type DecodedPreviewFrame,
} from "@/features/editor/preview-readback/preview-readback";
import { driveNativeTransport } from "@/features/editor/player/native-transport-driver";
import { driveNativeAudio } from "@/features/editor/player/native-audio-driver";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

export interface QueuedVisionFrame {
	id: string;
	dataUrl: string;
	mediaType: "image/jpeg";
	timeMs: number;
	question: string;
	source: "native-readback";
	createdAt: number;
}

interface VisionQueueState {
	frames: QueuedVisionFrame[];
	enqueue: (f: QueuedVisionFrame) => void;
	consume: () => QueuedVisionFrame | null;
}

export const useVisionQueue = create<VisionQueueState>((set) => ({
	frames: [],
	enqueue: (f) => set((s) => ({ frames: [...s.frames, f] })),
	consume: (): QueuedVisionFrame | null => {
		const first: QueuedVisionFrame | null =
			useVisionQueue.getState().frames[0] ?? null;
		if (first) set((s) => ({ frames: s.frames.slice(1) }));
		return first;
	},
}));

const MAX_DIMENSION = 768;

/** How long to wait for a delivered frame at the requested position. */
const CAPTURE_FRAME_TIMEOUT_MS = 1500;
const CAPTURE_POLL_MS = 40;

/**
 * Wait until the pipeline delivers a frame we have not seen yet. Polling the
 * readback instead of sleeping a fixed interval means inspect_frame captures
 * the frame for the position it actually seeked to, even when the decoder is
 * slow — and returns as soon as that frame lands.
 */
async function awaitFreshFrame(
	afterSequence: number | null,
	timeoutMs = CAPTURE_FRAME_TIMEOUT_MS,
): Promise<DecodedPreviewFrame | null> {
	const deadline = Date.now() + timeoutMs;
	for (;;) {
		const frame = await readLatestNativeFrame();
		if (frame && frame.sequence !== afterSequence) return frame;
		if (Date.now() >= deadline) return null;
		await new Promise<void>((r) => setTimeout(r, CAPTURE_POLL_MS));
	}
}

function scaleCanvas(canvas: HTMLCanvasElement): HTMLCanvasElement {
	if (canvas.width <= MAX_DIMENSION) return canvas;
	const scale = MAX_DIMENSION / canvas.width;
	const c = document.createElement("canvas");
	c.width = Math.round(canvas.width * scale);
	c.height = Math.round(canvas.height * scale);
	c.getContext("2d")?.drawImage(canvas, 0, 0, c.width, c.height);
	return c;
}

/** Scale a delivered frame down to a vision-sized JPEG. */
function rasterize(frame: DecodedPreviewFrame): {
	dataUrl: string;
	source: "native-readback";
} {
	const c = document.createElement("canvas");
	c.width = frame.width;
	c.height = frame.height;
	c.getContext("2d")?.putImageData(frameToImageData(frame), 0, 0);
	const scaled = scaleCanvas(c);
	return {
		dataUrl: scaled.toDataURL("image/jpeg", 0.8),
		source: "native-readback",
	};
}

export interface CaptureResult {
	ok: true;
	frameId: string;
	dataUrl: string;
	timeMs: number;
	source: "native-readback";
}

/**
 * Seek to timeMs (defaults to the current playhead), wait for the frame at that
 * position to be delivered, rasterize it, and enqueue for the model. Returns
 * the capture for the tool result.
 */
export async function captureFrameAt(
	timeMs: number | undefined,
	question: string,
): Promise<CaptureResult> {
	const t = timeMs ?? (engineStore.getState() as any).ui?.playheadTime ?? 0;
	const before = await readLatestNativeFrame();
	const beforeSequence = before?.sequence ?? null;

	if ((engineStore.getState() as any).ui?.playheadTime !== t) {
		void dispatchEditorCommand(setPlayhead(t));
		await driveNativeTransport({ type: "seek", timeMs: t });
		driveNativeAudio({ type: "seek", timeMs: t });
	}

	const frame = await awaitFreshFrame(beforeSequence);
	if (!frame) {
		throw new Error(
			"No preview frame was delivered for this position — cannot capture a frame.",
		);
	}

	const { dataUrl, source } = rasterize(frame);
	const frameId = `frame-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
	const queued: QueuedVisionFrame = {
		id: frameId,
		dataUrl,
		mediaType: "image/jpeg",
		timeMs: t,
		question,
		source,
		createdAt: Date.now(),
	};
	useVisionQueue.getState().enqueue(queued);
	return { ok: true, frameId, dataUrl, timeMs: t, source };
}

/** Whether the CURRENT connection model can see images. */
export function currentModelHasVision(
	modelId: string | null | undefined,
): boolean {
	return hasVisionCapability(modelId);
}
