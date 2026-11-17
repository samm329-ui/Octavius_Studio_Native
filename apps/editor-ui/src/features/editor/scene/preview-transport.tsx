"use client";

/**
 * scene/preview-transport.tsx — Preview monitor control zone (spec §6-21)
 *
 * Compact playback strip below the monitor: 2px progress track with a small
 * playhead, transport controls (step back / play-pause / step forward),
 * clip volume/mute (mirrors the timeline + Effect Controls volume parameter),
 * tabular timecode, monitor-grid cycle, and the clip-scale utility
 * right-aligned in the same row.
 *
 * ADDITIVE: the Player itself is canvas-only (no transport of its own), so
 * nothing is duplicated. Playback drives the SAME engine commands the rest
 * of the app uses (setPlaying / setPlayhead / setVolume) plus the native
 * transport + audio drivers.
 *
 * LIVE PLAYHEAD: the playhead/timecode subscribe with
 * { skipPlayhead: false } — the default selector skips playhead
 * notifications (perf guard for the whole inspector), which left this
 * timecode static during playback. The store writes at ~10Hz by design
 * (live-playhead.ts) — plenty for a scrubber + timecode.
 */

import { Slider } from "@/components/ui/slider";
import {
	Pause,
	Play,
	StepBack,
	StepForward,
	Volume1,
	Volume2,
	VolumeX,
} from "lucide-react";
import React, { useCallback, useRef, useState } from "react";
import {
	setPlayhead,
	setPlaying,
	setVolume,
} from "../engine/commands";
import { engineStore } from "../engine/engine-core";
import {
	useEngineDispatch,
	useEngineSelector,
} from "../engine/engine-provider";
import {
	selectAudibleVolumeTargets,
	selectDuration,
	selectFps,
	selectNaturalEndMs,
} from "../engine/selectors";
import ScaleControl from "./scale-control";
import GuidesPopover from "./guides/GuidesPopover";
import DisplayModeControl from "./display-mode-control";
import PreviewQualityControl from "./preview-quality-control";
import type { DisplayMode } from "../player/preview-geometry";
import { notePreviewTransport } from "../player/preview-transport-proof";
import {
	beginNativeSeek,
	driveNativeTransport,
	finishNativeSeek,
	isNativeTransportDriving,
	noteNativeSeek,
} from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";

import { formatTimecode } from "../utils/time";

const ACCENT = "var(--pc-accent)";
const TRACK = "var(--pc-surface-hover)";
const TEXT_PRIMARY = "var(--pc-text-primary)";
const TEXT_SECONDARY = "var(--pc-text-secondary)";

const PreviewTransport: React.FC<{
	gridMode?: unknown;
	onCycleGrid?: () => void;
	/** Active monitor display mode (Fit / Fill / Actual pixels). */
	displayMode?: DisplayMode;
	/** Called when the user picks a display mode. */
	onDisplayModeChange?: (next: DisplayMode) => void;
}> = ({ displayMode = "fit", onDisplayModeChange }) => {
	const dispatch = useEngineDispatch();
	// LIVE playhead: opt IN to playhead notifications (~10Hz store writes).
	const playheadMs = useEngineSelector((s) => s.ui?.playheadTime ?? 0, {
		skipPlayhead: false,
	});
	const isPlaying = useEngineSelector((s) => s.ui?.isPlaying ?? false);
	const fps = useEngineSelector(selectFps);
	const duration = useEngineSelector(selectDuration);
	const naturalEndMs = useEngineSelector(selectNaturalEndMs);

	// Same duration resolution the Player uses.
	const totalMs =
		naturalEndMs > 0 ? naturalEndMs : duration > 0 ? duration : 10000;
	const safeFps = fps > 0 ? fps : 30;

	const pct = totalMs > 0 ? Math.max(0, Math.min(1, playheadMs / totalMs)) : 0;
	const trackRef = useRef<HTMLDivElement>(null);
	const draggingRef = useRef(false);

	const seekToMs = useCallback(
		(ms: number) => {
		const t = Math.max(0, Math.min(totalMs, ms));
		dispatch(setPlayhead(t));
		// Actually drive the native preview transport so the readout reflects a
		// real native seek (not merely an observation of the web latch).
		// Phase 9: the native audio sink seeks alongside (disjoint coverage —
		// no arbitration; see native-audio-driver.ts).
		const nativeDriving = isNativeTransportDriving();
		const nativeSeek = driveNativeTransport({ type: "seek", timeMs: t, origin: "seekBarDrag" });
		driveNativeAudio({ type: "seek", timeMs: t });
		noteNativeSeek();
		notePreviewTransport("seek", nativeDriving, nativeSeek);
	},
		[dispatch, totalMs, safeFps],
	);

	const msFromPointer = useCallback(
		(clientX: number) => {
			const rect = trackRef.current?.getBoundingClientRect();
			if (!rect || rect.width === 0) return 0;
			const norm = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
			return norm * totalMs;
		},
		[totalMs],
	);

	const handleSeekDown = (e: React.PointerEvent<HTMLDivElement>) => {
		if (e.button !== 0) return;
		e.preventDefault();
		e.currentTarget.setPointerCapture(e.pointerId);
		draggingRef.current = true;
		// Capture whether playback was active: every native seek pauses by
		// design, and the release below resumes exactly that state.
		beginNativeSeek();
		seekToMs(msFromPointer(e.clientX));
	};
	const handleSeekMove = (e: React.PointerEvent<HTMLDivElement>) => {
		if (!draggingRef.current) return;
		seekToMs(msFromPointer(e.clientX));
	};
	const handleSeekEnd = (e: React.PointerEvent<HTMLDivElement>) => {
		if (!draggingRef.current) return;
		try {
			e.currentTarget.releasePointerCapture(e.pointerId);
		} catch {
			/* already released */
		}
		draggingRef.current = false;
		const { resume } = finishNativeSeek();
		if (resume && isNativeTransportDriving()) {
			const nativePlay = driveNativeTransport({ type: "play" });
			driveNativeAudio({ type: "play" });
			notePreviewTransport("resume", true, nativePlay);
		}
	};

	const stepFrame = useCallback(
		(dir: 1 | -1) => {
			const frame = Math.round((playheadMs / 1000) * safeFps);
		const next = Math.max(0, frame + dir);
		dispatch(setPlayhead((next / safeFps) * 1000));
		const nativeDriving = isNativeTransportDriving();
		const nativeStep = driveNativeTransport({ type: "stepFrames", frames: dir });
		// The sink must follow the stepped playhead, exactly as it does for a
		// transport seek — otherwise it keeps playing from the pre-step position.
		driveNativeAudio({ type: "seek", timeMs: (next / safeFps) * 1000 });
		notePreviewTransport("step", nativeDriving, nativeStep);
	},
		[dispatch, playheadMs, safeFps],
	);

	// ── Clip volume / mute — mirrors the timeline volume slider + Effect
	// Controls Volume row (same shared parameter, same audible-target redirect
	// for extraction-muted videos).
	const volumeValue = useEngineSelector((p) => {
		const ids = selectAudibleVolumeTargets(
			p as Parameters<typeof selectAudibleVolumeTargets>[0],
		);
		if (ids.length === 0) return 100;
		const clips =
			(
				p as unknown as {
					clips?: Record<string, { details?: Record<string, unknown> }>;
				}
			).clips ?? {};
		const first = clips[ids[0]];
		return (first?.details?.volume as number) ?? 100;
	});
	const lastNonZeroVolumeRef = useRef(100);
	if (volumeValue > 0) lastNonZeroVolumeRef.current = volumeValue;

	const applyVolume = useCallback(
		(v: number) => {
			const state = engineStore.getState() as Parameters<
				typeof selectAudibleVolumeTargets
			>[0];
			const ids = selectAudibleVolumeTargets(state);
			const clamped = Math.max(0, Math.min(200, Math.round(v)));
			for (const id of ids) {
				dispatch(setVolume(id, clamped));
			}
		},
		[dispatch],
	);

	const sliderVolume = React.useMemo(() => [volumeValue], [volumeValue]);

	const muted = volumeValue === 0;
	const toggleMute = () => {
		applyVolume(muted ? lastNonZeroVolumeRef.current : 0);
	};

	const iconBtn =
		"flex items-center justify-center rounded-md text-[var(--pc-text-secondary)] transition-colors hover:bg-white/[0.05] hover:text-[var(--pc-text-primary)] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[rgba(167,139,250,0.55)]";

	return (
		<div
			className="flex-none"
			style={{
				background: "#101014",
				borderTop: "1px solid rgba(255,255,255,0.06)",
			}}
		>
			<div style={{ padding: "8px 12px 9px" }}>
				{/* Progress track — 2px, small 6px playhead (NOT a mini timeline) */}
				<div
					className="mb-2 flex h-4 cursor-pointer items-center"
					onPointerDown={handleSeekDown}
					onPointerMove={handleSeekMove}
					onPointerUp={handleSeekEnd}
					onPointerCancel={handleSeekEnd}
				>
					<div
						ref={trackRef}
						className="relative w-full rounded-full"
						style={{ height: 2, background: TRACK }}
					>
						<div
							className="absolute top-0 bottom-0 left-0 rounded-full"
							style={{ width: `${pct * 100}%`, background: ACCENT }}
						/>
						<div
							className="pointer-events-none absolute top-1/2 rounded-full"
							style={{
								width: 6,
								height: 6,
								left: `${pct * 100}%`,
								transform: "translate(-50%, -50%)",
								background: ACCENT,
								boxShadow: "0 0 0 2px rgba(16,17,22,0.9)",
							}}
						/>
					</div>
				</div>

				{/* Control row: transport+volume → time → grid+zoom (spec §11) */}
				<div className="flex h-8 items-center gap-2">
					{/* Transport cluster */}
					<div className="flex flex-none items-center gap-1">
						<button
							type="button"
							onClick={() => stepFrame(-1)}
							title="Step back 1 frame"
							className={`${iconBtn} h-7 w-7`}
						>
							<StepBack className="h-[13px] w-[13px]" />
						</button>
						<button
							type="button"
							onClick={() => {
								dispatch(setPlaying(!isPlaying));
								// Both native legs. This button drove only the sink, so
								// pressing Play here started native AUDIO while the native
								// CLOCK never engaged — the mirror image of the header bug
								// (which drove the clock and no sink). `toggle` carries the
								// pre-click state, which is what the driver expects.
								driveNativeTransport({ type: "toggle", currentlyPlaying: isPlaying });
								driveNativeAudio(isPlaying ? { type: "pause" } : { type: "play" });
							}}
							title={isPlaying ? "Pause" : "Play"}
							className="flex h-8 w-8 flex-none items-center justify-center rounded-[7px] text-[var(--pc-text-primary)] transition-colors hover:bg-white/[0.07] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[rgba(167,139,250,0.55)]"
							style={{
								background: isPlaying ? "rgba(167,139,250,0.14)" : "var(--pc-surface-1)",
							}}
						>
							{isPlaying ? (
								<Pause className="h-[15px] w-[15px]" />
							) : (
								<Play className="h-[15px] w-[15px]" />
							)}
						</button>
						<button
							type="button"
							onClick={() => stepFrame(1)}
							title="Step forward 1 frame"
							className={`${iconBtn} h-7 w-7`}
						>
							<StepForward className="h-[13px] w-[13px]" />
						</button>
					</div>

					{/* Micro-separator (spec §23) */}
					<div className="h-[14px] w-px flex-none bg-white/[0.06]" />

					{/* Volume / mute — same shared parameter as the timeline + EC */}
					<div className="flex flex-none items-center gap-1.5">
						<button
							type="button"
							onClick={toggleMute}
							title={muted ? "Unmute clip audio" : "Mute clip audio"}
							className={`${iconBtn} h-7 w-7`}
						>
							{muted ? (
								<VolumeX className="h-[13px] w-[13px]" />
							) : volumeValue >= 100 ? (
								<Volume2 className="h-[13px] w-[13px]" />
							) : (
								<Volume1 className="h-[13px] w-[13px]" />
							)}
						</button>
						<div
							className="flex min-w-0 items-center"
							style={{ width: 56 }}
							title={`Clip volume — ${volumeValue}%`}
						>
							<Slider
								value={sliderVolume}
								min={0}
								max={200}
								step={1}
								onValueChange={([v]) => applyVolume(v)}
								className="h-0.5 w-full"
							/>
						</div>
					</div>

					<div className="flex-1" />

					{/* Timecode — current slightly stronger than total (spec §8) */}
					<div className="flex-none text-[12px] font-semibold tabular-nums tracking-tight">
						<span style={{ color: TEXT_PRIMARY }}>{formatTimecode(playheadMs, safeFps)}</span>
						<span style={{ color: TEXT_SECONDARY, fontWeight: 400 }}> / {formatTimecode(totalMs, safeFps)}</span>
					</div>

					<div className="flex-1" />

					{/* VIEW zone: display mode, guides, clip-scale */}
					<DisplayModeControl
						mode={displayMode}
						onChange={onDisplayModeChange ?? (() => {})}
					/>
					<PreviewQualityControl />
					<GuidesPopover />
					<ScaleControl />
				</div>
			</div>
		</div>
	);
};

export default PreviewTransport;
