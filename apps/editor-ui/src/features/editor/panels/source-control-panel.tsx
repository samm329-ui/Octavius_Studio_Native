"use client";

/**
 * Source Control Panel
 * ────────────────────
 * Independent source monitor with frame-based timeline.
 *
 *  - Drag media from project panel to preview
 *  - Frame-based timeline with In/Out markers on same track
 *  - In/Out playback (loops between { and } when set)
 *  - Insert to timeline (full, audio-only, video-only)
 *  - Keyboard: I = set In, O = set Out, Space = play/pause
 */

import { getDragData } from "@/components/shared/drag-data";
import { beginPointerMediaDrag, pointerMediaDragSession } from "../drag/pointer-media-drag";
import { applyMediaDropEffect, hasFileDrag, readMediaDragPayload, type MediaDragPayload } from "@/components/shared/media-drop-contract";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { type UploadedFile, placeMediaDrop } from "@/store/upload-store";
import { extractAudioOnly, extractVideoOnly } from "../utils/media-extraction";
import { toast } from "sonner";
import {
	AudioLines,
	Film,
	Pause,
	Play,
	SkipBack,
	SkipForward,
	Video,
	Volume2,
	VolumeX,
} from "lucide-react";
import { nanoid } from "nanoid";
import { useCallback, useEffect, useRef, useState } from "react";
import { usePanelSelection } from "../editor";

const DEFAULT_FPS = 30;
type SourceMediaType = UploadedFile["type"];

function normalizeSourceMediaType(value: unknown): SourceMediaType | null {
  if (value === "video" || value === "audio" || value === "image" || value === "adjustment" || value === "colormatte") {
    return value;
  }
  return null;
}

function sourceTextField(value: unknown): string | null {
  return typeof value === "string" && value.length > 0 ? value : null;
}

function sourceNumberField(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

// [media-debug] source-panel diagnosis: one log shape for every media-element
// lifecycle event, so a blank monitor / failed load can be told apart as
// wrong-URL vs 403/scope vs CSP vs decode failure.
const MEDIA_ERROR_NAMES: Record<number, string> = {
	1: "ABORTED",
	2: "NETWORK",
	3: "DECODE",
	4: "SRC_NOT_SUPPORTED",
};

function logMediaElementState(tag: string, event: string, el: HTMLMediaElement | null) {
	if (!el) {
		console.debug(`[media-debug] ${tag} ${event}`, { element: null });
		return;
	}
	const src = el.currentSrc || el.getAttribute("src") || "";
	console.debug(`[media-debug] ${tag} ${event}`, {
		srcAttr: el.getAttribute("src"),
		currentSrc: el.currentSrc || null,
		scheme: src ? src.split(":")[0] : null,
		// networkState: 0 EMPTY, 1 IDLE, 2 LOADING, 3 NO_SOURCE
		networkState: el.networkState,
		// readyState: 0 NOTHING, 1 METADATA, 2 CURRENT_DATA, 3 FUTURE_DATA, 4 ENOUGH_DATA
		readyState: el.readyState,
		errorCode: el.error?.code ?? null,
		errorName: el.error ? (MEDIA_ERROR_NAMES[el.error.code] ?? "UNKNOWN") : null,
		errorMessage: (el.error as unknown as { message?: unknown } | null)?.message ?? null,
		duration: Number.isFinite(el.duration) ? el.duration : String(el.duration),
		videoWidth: (el as HTMLVideoElement).videoWidth ?? null,
		videoHeight: (el as HTMLVideoElement).videoHeight ?? null,
	});
}

export default function SourceControlPanel() {
	const { selectedPanel } = usePanelSelection();
	const videoRef = useRef<HTMLVideoElement>(null);
	const scrubberRef = useRef<HTMLDivElement>(null);
	const [playing, setPlaying] = useState(false);
	// The <video> element is the single authority for playback state; React
	// only mirrors it for rendering. (The old mirror was hand-maintained across
	// togglePlay/handleEnded/… and drifted — a dead click where the UI showed
	// "Pause" while the element was already paused.)
	// Deps intentionally empty: the <video> element identity is stable and the
	// subscription covers every src change. eslint suppressed for the same reason.
	// eslint-disable-next-line react-hooks/exhaustive-deps
	useEffect(() => {
		const v = videoRef.current;
		if (!v) return;
		const onPlay = () => setPlaying(true);
		const onPause = () => setPlaying(false);
		const onEnded = () => setPlaying(false);
		v.addEventListener("play", onPlay);
		v.addEventListener("pause", onPause);
		v.addEventListener("ended", onEnded);
		return () => {
			v.removeEventListener("play", onPlay);
			v.removeEventListener("pause", onPause);
			v.removeEventListener("ended", onEnded);
		};
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, []);
	const [duration, setDuration] = useState(0);
	const [currentFrame, setCurrentFrame] = useState(0);
	const [inFrame, setInFrame] = useState<number | null>(null);
	const [outFrame, setOutFrame] = useState<number | null>(null);
	const [sourceSrc, setSourceSrc] = useState<string | null>(null);
	const [sourceName, setSourceName] = useState("");
	const [sourceAssetId, setSourceAssetId] = useState<string | null>(null);
	const [sourceNativePath, setSourceNativePath] = useState<string | undefined>(undefined);
	const [sourceMediaType, setSourceMediaType] = useState<SourceMediaType | null>(null);
	const [sourceType, setSourceType] = useState<"video" | "audio" | null>(null);
	const [dragOver, setDragOver] = useState(false);
	const [isScrubbing, setIsScrubbing] = useState(false);
	const [extracting, setExtracting] = useState<"audio" | "video" | null>(null);
	const [videoDimensions, setVideoDimensions] = useState<{
		width: number;
		height: number;
	} | null>(null);
	const [muted, setMuted] = useState(false);
	const animFrameRef = useRef<number | null>(null);

	const totalFrames = Math.floor(duration * DEFAULT_FPS);
	const inFrameClamped =
		inFrame !== null ? Math.min(inFrame, totalFrames) : null;
	const outFrameClamped =
		outFrame !== null ? Math.min(outFrame, totalFrames) : null;
	const hasSource = !!sourceSrc && totalFrames > 0;

	const handleLoadedMetadata = useCallback(() => {
		if (videoRef.current) {
			setDuration(videoRef.current.duration);
			// Store video dimensions for clip
			if (videoRef.current.videoWidth) {
				setVideoDimensions({
					width: videoRef.current.videoWidth,
					height: videoRef.current.videoHeight,
				});
			}
		}
	}, []);

	const syncFrameFromVideo = useCallback(() => {
		if (!videoRef.current) return;
		const t = videoRef.current.currentTime;
		const frame = Math.floor(t * DEFAULT_FPS);
		setCurrentFrame(frame);

		if (
			inFrameClamped !== null &&
			outFrameClamped !== null &&
			frame >= outFrameClamped
		) {
			videoRef.current.currentTime = inFrameClamped / DEFAULT_FPS;
			setCurrentFrame(inFrameClamped);
		}
	}, [inFrameClamped, outFrameClamped]);

	const startPlaybackLoop = useCallback(() => {
		if (animFrameRef.current) cancelAnimationFrame(animFrameRef.current);
		const loop = () => {
			syncFrameFromVideo();
			if (videoRef.current && !videoRef.current.paused) {
				animFrameRef.current = requestAnimationFrame(loop);
			}
		};
		animFrameRef.current = requestAnimationFrame(loop);
	}, [syncFrameFromVideo]);

	const stopPlaybackLoop = useCallback(() => {
		if (animFrameRef.current) {
			cancelAnimationFrame(animFrameRef.current);
			animFrameRef.current = null;
		}
	}, []);

	useEffect(() => {
		return () => stopPlaybackLoop();
	}, [stopPlaybackLoop]);

	const toggleMute = useCallback(() => {
		const el = videoRef.current;
		if (!el) return;
		const next = !el.muted;
		el.muted = next;
		setMuted(next);
	}, []);

	useEffect(() => {
		if (videoRef.current) videoRef.current.muted = muted;
	}, [sourceSrc, muted]);

	// [media-debug] source-panel diagnosis: every source change, with identity.
	useEffect(() => {
		console.debug("[media-debug] source state", {
			sourceSrc,
			scheme: sourceSrc ? sourceSrc.split(":")[0] : null,
			sourceName,
			sourceAssetId,
			sourceNativePath: sourceNativePath ?? null,
			sourceMediaType,
			sourceType,
			duration,
		});
	}, [sourceSrc, sourceName, sourceAssetId, sourceNativePath, sourceMediaType, sourceType, duration]);

	const handleEnded = useCallback(() => {
		if (inFrameClamped !== null && outFrameClamped !== null) {
			if (videoRef.current) {
				videoRef.current.currentTime = inFrameClamped / DEFAULT_FPS;
				setCurrentFrame(inFrameClamped);
				videoRef.current.play();
				startPlaybackLoop();
			}
		} else {
			stopPlaybackLoop();
		}
	}, [inFrameClamped, outFrameClamped, startPlaybackLoop, stopPlaybackLoop]);

	const togglePlay = useCallback(async () => {
		const video = videoRef.current;
		if (!video) {
			console.error("No video ref");
			return;
		}

		try {
			if (playing) {
				video.pause();
				stopPlaybackLoop();
			} else {
				if (inFrameClamped !== null && outFrameClamped !== null) {
					const startTime = inFrameClamped / DEFAULT_FPS;
					video.currentTime = startTime;
					setCurrentFrame(inFrameClamped);
				}
				await video.play();
				startPlaybackLoop();
			}
		} catch (err) {
			console.error("Play/Pause error:", err);
			stopPlaybackLoop();
		}
	}, [
		playing,
		inFrameClamped,
		outFrameClamped,
		startPlaybackLoop,
		stopPlaybackLoop,
	]);

	const stepFrame = useCallback(
		(direction: number) => {
			if (!videoRef.current) return;
			videoRef.current.pause();
			stopPlaybackLoop();
			const newTime = videoRef.current.currentTime + direction / DEFAULT_FPS;
			videoRef.current.currentTime = Math.max(0, Math.min(newTime, duration));
			setCurrentFrame(Math.floor(videoRef.current.currentTime * DEFAULT_FPS));
		},
		[duration, stopPlaybackLoop],
	);

	const setIn = useCallback(() => {
		if (!videoRef.current) return;
		setInFrame(Math.floor(videoRef.current.currentTime * DEFAULT_FPS));
	}, []);

	const setOut = useCallback(() => {
		if (!videoRef.current) return;
		setOutFrame(Math.floor(videoRef.current.currentTime * DEFAULT_FPS));
	}, []);

	const clearInOut = useCallback(() => {
		setInFrame(null);
		setOutFrame(null);
	}, []);

	const goToFrame = useCallback(
		(frame: number) => {
			if (!videoRef.current) return;
			const clamped = Math.max(0, Math.min(frame, totalFrames));
			videoRef.current.currentTime = clamped / DEFAULT_FPS;
			setCurrentFrame(clamped);
		},
		[totalFrames],
	);

	const handleScrubberClick = useCallback(
		(e: React.MouseEvent<HTMLDivElement>) => {
			if (!scrubberRef.current || !videoRef.current) return;
			const rect = scrubberRef.current.getBoundingClientRect();
			const x = e.clientX - rect.left;
			const pct = Math.max(0, Math.min(1, x / rect.width));
			const frame = Math.floor(pct * totalFrames);
			goToFrame(frame);
		},
		[totalFrames, goToFrame],
	);

	const handleScrubberDrag = useCallback(
		(e: React.MouseEvent<HTMLDivElement>) => {
			if (!isScrubbing) return;
			if (!scrubberRef.current || !videoRef.current) return;
			const rect = scrubberRef.current.getBoundingClientRect();
			const x = e.clientX - rect.left;
			const pct = Math.max(0, Math.min(1, x / rect.width));
			const frame = Math.floor(pct * totalFrames);
			goToFrame(frame);
		},
		[isScrubbing, totalFrames, goToFrame],
	);

	const insertToTimeline = useCallback(
		async (fileType?: "audio" | "video") => {
			if (!sourceSrc || !sourceMediaType) return;
			const sourceTypeForInsertion = sourceMediaType;
			const inSec = inFrameClamped !== null ? inFrameClamped / DEFAULT_FPS : 0;
			const outSec =
				outFrameClamped !== null ? outFrameClamped / DEFAULT_FPS : duration;
			let mediaType: SourceMediaType = fileType ?? sourceTypeForInsertion;
			let insertionSrc = sourceSrc;
			let insertionDuration = duration;
			let insertionRange = {
				sourceInMs: inSec * 1000,
				sourceOutMs: outSec * 1000,
			};
			setExtracting(mediaType === "audio" || mediaType === "video" ? mediaType : null);
			try {
				if ((inFrameClamped !== null || outFrameClamped !== null) && outSec <= inSec) {
					throw new Error("Source Out must be after Source In.");
				}
				const shouldExtract = sourceTypeForInsertion === "video" && (mediaType === "audio" || mediaType === "video");
				if (shouldExtract) {
					const extracted = mediaType === "audio"
						? await extractAudioOnly(sourceSrc, inSec, outSec)
						: await extractVideoOnly(sourceSrc, inSec, outSec, videoDimensions?.width, videoDimensions?.height);
					mediaType = extracted.type;
					insertionSrc = extracted.url;
					insertionDuration = extracted.duration;
					insertionRange = {
						sourceInMs: 0,
						sourceOutMs: extracted.duration * 1000,
					};
				} else if (mediaType !== sourceTypeForInsertion) {
					throw new Error("Only video sources can be extracted as another media type.");
				}
				const upload: UploadedFile = {
					id: sourceAssetId ?? nanoid(),
					fileName: sourceName || "Clip",
					filePath: insertionSrc,
					fileSize: 0,
					contentType: mediaType,
					type: mediaType,
					objectUrl: insertionSrc,
					nativePath: insertionSrc === sourceSrc ? sourceNativePath : undefined,
					status: "completed",
					progress: 100,
					createdAt: Date.now(),
					duration: insertionDuration,
					width: videoDimensions?.width ?? 1920,
					height: videoDimensions?.height ?? 1080,
					fps: DEFAULT_FPS,
				};
				const result = await placeMediaDrop({ upload, range: insertionRange });
				if (!result.success) {
					throw new Error(result.error ?? "Could not add source to timeline");
				}
			} catch (error) {
				const message = error instanceof Error ? error.message : "Could not add source to timeline";
				toast.error(message);
			} finally {
				setExtracting(null);
			}
		},
		[
			sourceSrc,
			sourceMediaType,
			sourceName,
			sourceAssetId,
			sourceNativePath,
			duration,
			inFrameClamped,
			outFrameClamped,
			videoDimensions,
		],
	);

	const buildDragPayload = useCallback(
		(fileType?: string) => {
			if (!sourceSrc || !sourceMediaType) return null;
			const ft = fileType || sourceMediaType;
			const inSec = inFrameClamped !== null ? inFrameClamped / DEFAULT_FPS : 0;
			const outSec =
				outFrameClamped !== null ? outFrameClamped / DEFAULT_FPS : duration;

			return {
				kind: "media",
				type: ft,
				mediaType: ft,
				id: sourceAssetId ?? undefined,
				src: sourceSrc,
				nativePath: sourceNativePath,
				name: sourceName,
				fileType: ft,
				duration,
				durationMs: duration * 1000,
				sourceInMs: inSec * 1000,
				sourceOutMs: outSec * 1000,
				trimFrom: inSec,
				trimTo: outSec,
				hasInOut: inFrameClamped !== null && outFrameClamped !== null,
				width: videoDimensions?.width ?? 1920,
				height: videoDimensions?.height ?? 1080,
				fps: DEFAULT_FPS,
			};
		},
		[
			sourceSrc,
			sourceMediaType,
			sourceName,
			sourceAssetId,
			sourceNativePath,
			duration,
			inFrameClamped,
			outFrameClamped,
			videoDimensions,
		],
	);

	const handlePointerDown = useCallback(
		(e: React.PointerEvent) => {
			const payload = buildDragPayload();
			if (!payload) {
				return;
			}
			beginPointerMediaDrag(e, payload as unknown as MediaDragPayload, "source");
		},
		[buildDragPayload],
	);

	const handlePointerCancel = useCallback(() => {
		pointerMediaDragSession.cancel();
	}, []);

	const handleDragOver = useCallback((e: React.DragEvent) => {
		e.stopPropagation();
		const payload = readMediaDragPayload(e.dataTransfer, getDragData());
		const playableSrc = typeof payload?.src === "string" && payload.src.length > 0
			? payload.src
			: typeof payload?.details?.src === "string" && payload.details.src.length > 0
				? payload.details.src
				: null;
		applyMediaDropEffect(e, playableSrc !== null || hasFileDrag(e.dataTransfer));
		setDragOver(true);
	}, []);

	const handleDragLeave = useCallback((e: React.DragEvent) => {
		e.preventDefault();
		e.stopPropagation();
		setDragOver(false);
	}, []);

	const handleDrop = useCallback(
		(e: React.DragEvent) => {
			e.preventDefault();
			e.stopPropagation();
			setDragOver(false);

		const item = readMediaDragPayload(e.dataTransfer, getDragData());
		// [media-debug] source-panel diagnosis: the raw payload that arrived.
		console.debug("[media-debug] source drop raw payload", {
			hasItem: !!item,
			topSrc: sourceTextField(item?.src),
			detailsSrc: sourceTextField(item?.details?.src),
			mediaType: (item as any)?.mediaType ?? null,
			fileType: (item as any)?.fileType ?? null,
			type: (item as any)?.type ?? null,
			id: sourceTextField((item as any)?.id),
			name: sourceTextField((item as any)?.name),
			nativePath: sourceTextField((item as any)?.nativePath) ?? sourceTextField((item as any)?.details?.nativePath),
			duration: sourceNumberField((item as any)?.duration) ?? null,
			durationMs: sourceNumberField((item as any)?.durationMs) ?? null,
			metadataDuration: sourceNumberField((item as any)?.metadata?.duration) ?? null,
			width: sourceNumberField((item as any)?.width) ?? sourceNumberField((item as any)?.details?.width) ?? null,
			height: sourceNumberField((item as any)?.height) ?? sourceNumberField((item as any)?.details?.height) ?? null,
		});
		const itemSrc = sourceTextField(item?.src) ?? sourceTextField(item?.details?.src);
		if (item && itemSrc) {
				const mediaType = normalizeSourceMediaType(item.mediaType ?? item.fileType ?? item.type);
				const mediaId = sourceTextField(item.id);
				if (!mediaType) return;
				const isVideo = mediaType === "video";
				const isAudio = mediaType === "audio";
				const durationMs = sourceNumberField(item.durationMs);
				const durationSec = sourceNumberField(item.duration) ?? sourceNumberField(item.metadata?.duration);
				const dur = durationMs && durationMs > 0
					? durationMs / 1000
					: durationSec && durationSec > 0
						? durationSec
						: 5;

			// [media-debug] source-panel diagnosis: what the monitor will load.
			console.debug("[media-debug] source drop resolved", {
				itemSrc,
				scheme: itemSrc.split(":")[0],
				mediaType,
				mediaId,
				name: sourceTextField(item.name) ?? "Dropped clip",
				nativePath: sourceTextField(item.nativePath) ?? sourceTextField(item.details?.nativePath) ?? undefined,
				resolvedDurationSec: dur,
				renderBranch: isAudio ? "audio-element" : isVideo ? "video-element" : "none",
			});
			setSourceSrc(itemSrc);
			setSourceName(sourceTextField(item.name) ?? "Dropped clip");
			setSourceAssetId(mediaId);
			setSourceNativePath(sourceTextField(item.nativePath) ?? sourceTextField(item.details?.nativePath) ?? undefined);
				setSourceMediaType(mediaType);
				setSourceType(isAudio ? "audio" : isVideo ? "video" : null);
				setDuration(dur);
				setVideoDimensions(null);
				setInFrame(null);
				setOutFrame(null);
				setCurrentFrame(0);
				stopPlaybackLoop();
				if (videoRef.current) {
					videoRef.current.currentTime = 0;
					videoRef.current.load();
				}
				return;
			}

			// Fall back to file drop from file system
			const files = e.dataTransfer.files;
			if (files.length > 0) {
				const file = files[0];
				if (file.type.startsWith("video/") || file.type.startsWith("audio/")) {
					const url = URL.createObjectURL(file);
					const mediaType: SourceMediaType = file.type.startsWith("video/") ? "video" : "audio";
					setSourceSrc(url);
					setSourceName(file.name);
					setSourceAssetId(null);
					setSourceNativePath(undefined);
					setSourceMediaType(mediaType);
					setSourceType(mediaType);
					setInFrame(null);
					setOutFrame(null);
					setVideoDimensions(null);
					setCurrentFrame(0);
					stopPlaybackLoop();
					if (videoRef.current) videoRef.current.currentTime = 0;
				}
			}
		},
		[stopPlaybackLoop],
	);

	useEffect(() => pointerMediaDragSession.registerTarget({
		id: "source-control-pointer-media",
		kind: "source",
		canAccept: () => true,
		onHover: () => {
			setDragOver(true);
		},
		onLeave: () => {
			setDragOver(false);
		},
		onDrop: (_hit, payload) => {
			const serialized = JSON.stringify(payload);
			const synthetic = {
				preventDefault: () => undefined,
				stopPropagation: () => undefined,
				dataTransfer: {
					getData: (format: string) =>
						format === "application/x-octavius-media" || format === "text/plain" ? serialized : "",
					files: [] as unknown as FileList,
				},
			} as unknown as React.DragEvent;
			handleDrop(synthetic);
		},
	}), [handleDrop]);

	useEffect(() => {
		const handleKeyDown = (e: KeyboardEvent) => {
			if (!sourceSrc) return;
			if (selectedPanel !== "source") return;
			if (
				e.target instanceof HTMLInputElement ||
				e.target instanceof HTMLTextAreaElement
			)
				return;
			switch (e.key.toLowerCase()) {
				case "i":
					e.preventDefault();
					setIn();
					break;
				case "o":
					e.preventDefault();
					setOut();
					break;
				case " ":
					e.preventDefault();
					togglePlay();
					break;
				case "arrowleft":
					e.preventDefault();
					stepFrame(-1);
					break;
				case "arrowright":
					e.preventDefault();
					stepFrame(1);
					break;
			}
		};
		window.addEventListener("keydown", handleKeyDown);
		return () => window.removeEventListener("keydown", handleKeyDown);
	}, [sourceSrc, selectedPanel, setIn, setOut, togglePlay, stepFrame]);

	const formatTimecode = (frame: number) => {
		const totalSec = frame / DEFAULT_FPS;
		const h = Math.floor(totalSec / 3600);
		const m = Math.floor((totalSec % 3600) / 60);
		const s = Math.floor(totalSec % 60);
		const f = frame % DEFAULT_FPS;
		return `${h.toString().padStart(2, "0")}:${m.toString().padStart(2, "0")}:${s.toString().padStart(2, "0")}:${f.toString().padStart(2, "0")}`;
	};

	const playheadPct = totalFrames > 0 ? (currentFrame / totalFrames) * 100 : 0;
	const inPct =
		totalFrames > 0 && inFrameClamped !== null
			? (inFrameClamped / totalFrames) * 100
			: null;
	const outPct =
		totalFrames > 0 && outFrameClamped !== null
			? (outFrameClamped / totalFrames) * 100
			: null;

	const frameMarkers = [];
	const markerInterval = Math.max(1, Math.floor(totalFrames / 20));
	for (let f = 0; f <= totalFrames; f += markerInterval) {
		frameMarkers.push(f);
	}

	return (
		<div className="studio-panel flex flex-col h-full overflow-hidden">
			<div className="flex items-center justify-between px-3 py-1.5 border-b border-[rgba(255,255,255,0.04)]">
				<span className="text-[11px] font-medium text-foreground/90 normal-case">
					Source: {sourceName || "No clip selected"}
				</span>
			</div>

			<div
				data-media-drop-zone="source"
				className={cn(
					"relative flex-1 bg-black/55 flex items-center justify-center min-h-[120px] transition-colors px-3 py-3",
					dragOver && "bg-blue-500/10 ring-2 ring-blue-400/50 ring-inset",
				)}
				onDragOver={handleDragOver}
				onDragLeave={handleDragLeave}
				onDrop={handleDrop}
			>
				{sourceSrc && sourceType === "video" ? (
					<div
						className="w-full h-full relative overflow-hidden rounded-lg"
						onPointerDown={handlePointerDown}
						onPointerCancel={handlePointerCancel}
						style={{ touchAction: "none" }}
					>
					<video
						ref={videoRef}
						src={sourceSrc}
						className="w-full h-full object-contain cursor-pointer"
						playsInline
						onLoadStart={(e) => logMediaElementState("source-video", "loadstart", e.currentTarget)}
						onLoadedMetadata={(e) => { logMediaElementState("source-video", "loadedmetadata", e.currentTarget); handleLoadedMetadata(); }}
						onLoadedData={(e) => logMediaElementState("source-video", "loadeddata", e.currentTarget)}
						onCanPlay={(e) => logMediaElementState("source-video", "canplay", e.currentTarget)}
						onCanPlayThrough={(e) => logMediaElementState("source-video", "canplaythrough", e.currentTarget)}
						onStalled={(e) => logMediaElementState("source-video", "stalled", e.currentTarget)}
						onSuspend={(e) => logMediaElementState("source-video", "suspend", e.currentTarget)}
						onAbort={(e) => logMediaElementState("source-video", "abort", e.currentTarget)}
						onEmptied={(e) => logMediaElementState("source-video", "emptied", e.currentTarget)}
						onError={(e) => logMediaElementState("source-video", "error", e.currentTarget)}
						onEnded={handleEnded}
						onClick={togglePlay}
					/>
					</div>
				) : sourceSrc && sourceMediaType === "image" ? (
					<div
						className="flex w-full h-full items-center justify-center cursor-grab"
						onPointerDown={handlePointerDown}
						onPointerCancel={handlePointerCancel}
						style={{ touchAction: "none" }}
					>
						<img src={sourceSrc} alt={sourceName || "Source image"} className="max-h-full max-w-full object-contain" />
					</div>
				) : sourceSrc && sourceType === "audio" ? (
					<div
						className="flex flex-col items-center gap-3 text-muted-foreground cursor-grab"
						onPointerDown={handlePointerDown}
						onPointerCancel={handlePointerCancel}
						style={{ touchAction: "none" }}
					>
						<AudioLines className="w-12 h-12 opacity-30" />
						<span className="text-xs">{sourceName}</span>
					<audio
						ref={videoRef as any}
						src={sourceSrc}
						onLoadStart={(e) => logMediaElementState("source-audio", "loadstart", e.currentTarget)}
						onLoadedMetadata={(e) => { logMediaElementState("source-audio", "loadedmetadata", e.currentTarget); handleLoadedMetadata(); }}
						onLoadedData={(e) => logMediaElementState("source-audio", "loadeddata", e.currentTarget)}
						onCanPlay={(e) => logMediaElementState("source-audio", "canplay", e.currentTarget)}
						onCanPlayThrough={(e) => logMediaElementState("source-audio", "canplaythrough", e.currentTarget)}
						onStalled={(e) => logMediaElementState("source-audio", "stalled", e.currentTarget)}
						onSuspend={(e) => logMediaElementState("source-audio", "suspend", e.currentTarget)}
						onAbort={(e) => logMediaElementState("source-audio", "abort", e.currentTarget)}
						onEmptied={(e) => logMediaElementState("source-audio", "emptied", e.currentTarget)}
						onError={(e) => logMediaElementState("source-audio", "error", e.currentTarget)}
						onEnded={handleEnded}
					/>
					</div>
				) : (
					<div className="flex flex-col items-center gap-2 text-muted-foreground">
						<Film className="w-8 h-8 opacity-25" strokeWidth={1.5} />
						<span className="text-[10px] text-muted-foreground">Select a media asset to open in Source</span>
					</div>
				)}
			</div>

			{/* Frame-based timeline */}
			<div className="px-3 py-1.5 border-t border-[rgba(255,255,255,0.04)]">
				{/* Timecode display — centered current stays anchored; sides stay muted when no source */}
				{(() => {
						return (
						<div className="grid grid-cols-[1fr_auto_1fr] items-center gap-2 mb-1">
							<span className={`studio-timecode text-[10px] tabular-nums justify-self-start ${hasSource ? "text-primary" : "text-muted-foreground/40"}`}>
								{hasSource ? formatTimecode(inFrameClamped ?? 0) : "--:--:--:--"}
							</span>
							<span className={`studio-timecode text-[16px] tabular-nums font-medium justify-self-center text-center ${hasSource ? "text-foreground" : "text-muted-foreground/40"}`}>
								{hasSource ? formatTimecode(currentFrame) : "--:--:--:--"}
							</span>
							<span className={`studio-timecode text-[10px] tabular-nums justify-self-end ${hasSource ? "text-primary" : "text-muted-foreground/40"}`}>
								{hasSource ? formatTimecode(outFrameClamped ?? totalFrames) : "--:--:--:--"}
							</span>
						</div>
					);
				})()}

				{/* Frame ruler with tick marks */}
				<div
					ref={scrubberRef}
					className={`relative h-6 bg-[#18181D] rounded-full select-none overflow-hidden border border-[rgba(255,255,255,0.04)] ${hasSource ? "cursor-pointer" : "cursor-default opacity-60 pointer-events-none"}`}
					onClick={hasSource ? handleScrubberClick : undefined}
					onMouseDown={hasSource ? (e) => {
						setIsScrubbing(true);
						handleScrubberClick(e);
					} : undefined}
					onMouseMove={hasSource ? handleScrubberDrag : undefined}
					onMouseUp={() => setIsScrubbing(false)}
					onMouseLeave={() => setIsScrubbing(false)}
				>
					{/* In/Out range highlight */}
					{inPct !== null && outPct !== null && (
						<div
							className="absolute top-0 bottom-0 bg-primary/15"
							style={{
								left: `${inPct}%`,
								width: `${outPct - inPct}%`,
							}}
						/>
					)}

					{/* Frame tick marks */}
					{frameMarkers.map((f) => {
						const pct = (f / totalFrames) * 100;
						const isSecond = f % DEFAULT_FPS === 0;
						return (
							<div
								key={f}
								className="absolute bottom-0 bg-muted-foreground/45"
								style={{
									left: `${pct}%`,
									width: "1px",
									height: isSecond ? "8px" : "4px",
								}}
							/>
						);
					})}

					{/* In marker */}
					{inPct !== null && (
						<div
							className="absolute top-0 bottom-0 w-[2px] bg-primary"
							style={{ left: `${inPct}%`, transform: "translateX(-1px)" }}
						>
							<div className="absolute -top-0.5 left-1/2 -translate-x-1/2 w-1.5 h-1 bg-primary rounded-sm" />
						</div>
					)}

					{/* Out marker */}
					{outPct !== null && (
						<div
							className="absolute top-0 bottom-0 w-[2px] bg-primary"
							style={{ left: `${outPct}%`, transform: "translateX(-1px)" }}
						>
							<div className="absolute -top-0.5 left-1/2 -translate-x-1/2 w-1.5 h-1 bg-primary rounded-sm" />
						</div>
					)}

					{/* Playhead */}
					<div
						className="absolute top-0 bottom-0 w-[2px] bg-primary transition-none"
						style={{ left: `${playheadPct}%`, transform: "translateX(-1px)" }}
					>
						<div className="absolute -top-0.5 left-1/2 -translate-x-1/2 w-2.5 h-1.5 bg-primary rounded-sm" />
					</div>
				</div>

				{/* Frame number */}
				<div className="flex items-center justify-between mt-0.5">
					<span className="text-[9px] text-muted-foreground">0</span>
					<span className="text-[9px] text-muted-foreground">
						{hasSource ? `Frame ${currentFrame} / ${totalFrames}` : "Frame -- / --"}
					</span>
					<span className="text-[9px] text-muted-foreground">
						{hasSource ? totalFrames : "--"}
					</span>
				</div>
			</div>

			{/* Transport controls */}
			<div className="flex items-center justify-center gap-1 px-2 py-1.5 border-t border-[rgba(255,255,255,0.04)]">
				<Button
					variant="ghost"
					size="sm"
					disabled={!hasSource}
					className="h-7 w-7 shrink-0 font-mono text-[10px] rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] disabled:opacity-35 disabled:pointer-events-none"
					onClick={setIn}
					title="Set In Point (I)"
				>
					[
				</Button>
				<Button
					variant="ghost"
					size="icon"
					disabled={!hasSource}
					className="h-7 w-7 shrink-0 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] disabled:opacity-35 disabled:pointer-events-none"
					onClick={() => stepFrame(-1)}
					title="Previous Frame (Left)"
				>
					<SkipBack className="w-3 h-3" />
				</Button>
				<Button
					variant="ghost"
					size="icon"
					disabled={!hasSource}
					className="h-7 w-7 shrink-0 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] disabled:opacity-35 disabled:pointer-events-none"
					onClick={togglePlay}
					title="Play/Pause (Space)"
				>
					{playing ? (
						<Pause className="w-3 h-3" />
					) : (
						<Play className="w-3 h-3" />
					)}
				</Button>
				<Button
					variant="ghost"
					size="icon"
					disabled={!hasSource}
					className="h-7 w-7 shrink-0 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] disabled:opacity-35 disabled:pointer-events-none"
					onClick={() => stepFrame(1)}
					title="Next Frame (Right)"
				>
					<SkipForward className="w-3 h-3" />
				</Button>
				<Button
					variant="ghost"
					size="sm"
					disabled={!hasSource}
					className="h-7 w-7 shrink-0 font-mono text-[10px] rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] disabled:opacity-35 disabled:pointer-events-none"
					onClick={setOut}
					title="Set Out Point (O)"
				>
					]
				</Button>
				<div className="w-px h-4 bg-[rgba(255,255,255,0.08)] mx-0.5" />
				<Button
					variant="ghost"
					size="icon"
					className="h-6 w-6 shrink-0"
					disabled={!sourceSrc || (sourceMediaType !== "video" && sourceMediaType !== "audio") || duration <= 0 || extracting !== null}
					onClick={() => insertToTimeline("audio")}
					title="Extract audio only"
				>
					{extracting === "audio" ? (
						<div className="w-3.5 h-3.5 border-2 border-gray-400 border-t-transparent rounded-full animate-spin" />
					) : (
						<Volume2 className="w-3.5 h-3.5" />
					)}
				</Button>
				<Button
					variant="ghost"
					size="icon"
					className="h-6 w-6 shrink-0"
					disabled={!sourceSrc || sourceMediaType !== "video" || duration <= 0 || extracting !== null}
					onClick={() => insertToTimeline("video")}
					title="Extract video only"
				>
					<Video className="w-3.5 h-3.5" />
				</Button>
				<div className="w-px h-4 bg-[rgba(255,255,255,0.08)] mx-0.5" />
				<Button
					variant="ghost"
					size="icon"
					className="h-6 w-6 shrink-0"
					disabled={!sourceSrc}
					onClick={toggleMute}
					title={muted ? "Unmute (Source)" : "Mute (Source)"}
				>
					{muted ? (
						<VolumeX className="w-3.5 h-3.5" />
					) : (
						<Volume2 className="w-3.5 h-3.5" />
					)}
				</Button>
			</div>
		</div>
	);
}
