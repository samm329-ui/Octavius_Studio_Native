"use client";

/**
 * Mask Path tracking toolbar (inspector): backward / forward / both runs,
 * per-keyframe navigation, method picker and live progress.
 *
 * The tracker call and track writing live in `mask-tracking-actions`; this
 * component only owns the transient run/progress UI.
 */

import React, { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { engineStore } from "../../engine/engine-core";
import { getProjectSwitchGeneration } from "../../bridge/project-switch";
import {
	Loader2,
	Play,
	Repeat,
	Rewind,
	Settings,
	SkipBack,
	SkipForward,
} from "@/components/shared/premium-lucide";
import {
	hasMaskTrack,
	seekToMaskKeyframe,
	trackMask,
	trackVosMask,
	type MaskTrackDirection,
	type MaskTrackProgress,
} from "./mask-tracking-actions";
import type { MaskTrackingMethod } from "../../bridge/native-mask-tracking-client";
import { useKeyframeStore } from "../../store/use-keyframe-store";
import type { Mask } from "../../engine/engine-core";

const TRACK_METHODS: { value: MaskTrackingMethod; label: string }[] = [
	{ value: "position", label: "Position" },
	{ value: "position-rotation", label: "Position + Rotation" },
	{ value: "position-scale-rotation", label: "Position + Scale + Rotation" },
];

const TRACK_BUTTONS: {
	direction: MaskTrackDirection;
	label: string;
	icon: React.ReactNode;
}[] = [
	{ direction: "backward", label: "Track backward from playhead", icon: <Rewind className="w-2.5 h-2.5" /> },
	{ direction: "forward", label: "Track forward from playhead", icon: <Play className="w-2.5 h-2.5" /> },
	{ direction: "both", label: "Track both directions", icon: <Repeat className="w-2.5 h-2.5" /> },
];

export interface MaskTrackControlsProps {
	clipId: string;
	maskId: string;
	mask?: Mask;
	onUpdate?: (mask: Mask) => void;
}

export const MaskTrackControls: React.FC<MaskTrackControlsProps> = ({ clipId, maskId, mask, onUpdate }) => {
	const { keyframesByClip } = useKeyframeStore();
	const isAiMask = !!(mask?.maskAssetId || mask?.matteSetId || mask?.name?.includes("(AI)"));
	const tracked = useMemo(
		() => (isAiMask ? !!mask?.matteSetId : hasMaskTrack(clipId, maskId)),
		[clipId, maskId, isAiMask, mask?.matteSetId, keyframesByClip],
	);

	// In-flight run and the outcome from the last completed run are separate,
	// explicit facts — never a mixture of half-updated flags.
	const [active, setActive] = useState<{
		direction: MaskTrackDirection;
		progress: MaskTrackProgress | null;
	} | null>(null);
	const [status, setStatus] = useState<string | null>(null);
	const runGeneration = useRef(0);
	useLayoutEffect(() => {
		++runGeneration.current;
		setActive(null);
		return () => { ++runGeneration.current; };
	}, [clipId, maskId]);
	const [showSettings, setShowSettings] = useState(false);
	const [method, setMethod] = useState<MaskTrackingMethod>("position-scale-rotation");

	const runTrack = useCallback(
		async (direction: MaskTrackDirection) => {
			if (active) return;
			const request = ++runGeneration.current;
			const projectGeneration = getProjectSwitchGeneration();
			const originalClip = engineStore.getState().clips[clipId];
			const current = () => request === runGeneration.current &&
				projectGeneration === getProjectSwitchGeneration() &&
				engineStore.getState().clips[clipId] === originalClip;
			setActive({ direction, progress: null });
			setStatus(null);
			const setProgress = (p: MaskTrackProgress | null) => {
				if (current()) setActive((a) => (a && a.direction === direction ? { ...a, progress: p } : a));
			};
			try {
				if (isAiMask) {
					// Workflow 2: SAM 2.1 Recurrent VOS tracking for AI object masks
					const outcome = await trackVosMask(clipId, maskId, direction, setProgress);
					if (!current()) return;
					if (outcome.error) {
						setStatus(outcome.error);
					} else if (outcome.frames > 0) {
						if (mask && onUpdate && outcome.matteSetId) {
							onUpdate({
								...mask,
								matteSetId: outcome.matteSetId,
								matteVersion: outcome.matteVersion,
							matteStorage: "native",
								matteTimeDomain: "clip",
							mattePtsUs: undefined,
							});
						}
						const confidence =
							outcome.confidence !== null
								? ` · confidence ${Math.round(outcome.confidence * 100)}%`
								: "";
						setStatus(
							`VOS tracked ${outcome.frames} frames${confidence}${
								outcome.lostReason ? ` — ${outcome.lostReason}` : ""
							}`,
						);
					} else {
						setStatus(outcome.lostReason ?? "No frames tracked");
					}
				} else {
					// Workflow 1: Classical optical-flow tracking for geometric masks
					const outcome = await trackMask(clipId, maskId, method, direction, setProgress);
					if (outcome.unavailable) {
						setStatus("Native tracker unavailable in this build");
					} else if (outcome.error) {
						setStatus(outcome.error);
					} else if (outcome.frames > 0) {
						const confidence =
							outcome.confidence !== null
								? ` · confidence ${Math.round(outcome.confidence * 100)}%`
								: "";
						const lowConfidence =
							outcome.confidence !== null && outcome.confidence < 0.6
								? " — low confidence, check the path"
								: "";
						setStatus(
							`Tracked ${outcome.frames} frames${confidence}${
								outcome.lostReason ? ` — ${outcome.lostReason}` : ""
							}${lowConfidence}`,
						);
					} else {
						setStatus(outcome.lostReason ?? "No frames tracked");
					}
				}
			} finally {
				if (request === runGeneration.current) setActive(null);
			}
		},
		[clipId, maskId, isAiMask, mask, onUpdate, method, active],
	);

	const seekTrack = useCallback(
		(direction: "prev" | "next") => seekToMaskKeyframe(clipId, maskId, direction),
		[clipId, maskId],
	);

	return (
		<>
			<div className="flex items-center gap-1 py-1">
				<span className="text-[9px] flex-1">Mask Path</span>
				<button
					onClick={() => seekTrack("prev")}
					disabled={!tracked}
					className="p-1 hover:bg-muted/30 rounded disabled:opacity-40"
					title="Previous mask keyframe"
				>
					<SkipBack className="w-2.5 h-2.5" />
				</button>
				{TRACK_BUTTONS.map((button) => (
					<button
						key={button.direction}
						onClick={() => runTrack(button.direction)}
						disabled={active !== null}
						className={`p-1 hover:bg-muted/30 rounded disabled:opacity-40 ${
							active?.direction === button.direction ? "text-primary" : ""
						}`}
						title={button.label}
					>
						{active?.direction === button.direction ? (
							<Loader2 className="w-2.5 h-2.5 animate-spin" />
						) : (
							button.icon
						)}
					</button>
				))}
				<button
					onClick={() => seekTrack("next")}
					disabled={!tracked}
					className="p-1 hover:bg-muted/30 rounded disabled:opacity-40"
					title="Next mask keyframe"
				>
					<SkipForward className="w-2.5 h-2.5" />
				</button>
				<div className="relative">
					<button
						onClick={() => setShowSettings((v) => !v)}
						className="p-1 hover:bg-muted/30 rounded"
						title="Tracker settings"
					>
						<Settings className="w-2.5 h-2.5" />
					</button>
					{showSettings && (
						<div className="absolute right-0 top-full z-50 mt-1 bg-black border border-border/50 rounded-md py-1 min-w-[150px]">
							{TRACK_METHODS.map((option) => (
								<button
									key={option.value}
									onClick={() => {
										setMethod(option.value);
										setShowSettings(false);
									}}
									className={`w-full text-left px-2 py-1 text-[9px] hover:bg-muted/30 ${
										method === option.value ? "text-primary" : ""
									}`}
								>
									{method === option.value ? "• " : ""}
									{option.label}
								</button>
							))}
						</div>
					)}
				</div>
			</div>

			{(status || active?.progress) && (
				<div className="text-[8px] text-muted-foreground px-1 pb-1">
					{active?.progress
						? `${active.progress.direction} - ${active.progress.done}/${active.progress.total} frames`
						: status}
				</div>
			)}
		</>
	);
};

export default MaskTrackControls;
