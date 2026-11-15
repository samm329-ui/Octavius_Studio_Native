"use client";

/**
 * auto-cut-silence-panel.tsx â€” Redesigned Dialog for Smart Auto Cut Silence
 *
 * 5-section layout:
 * 1. Header â€” minimal with purple accent
 * 2. Summary Cards â€” 4 equal cards (Original, After Cut, Reduction, Cuts)
 * 3. Controls â€” Preset buttons + Threshold slider
 * 4. Interactive Waveform â€” Canvas with region overlays, trim handles, playhead
 * 5. Audio Preview â€” Single button with playhead animation + bottom stats
 */

import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { AlertCircle, Scissors } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { measureClipSpeechWindows } from "../engine/silence-native";
import { setPlayhead } from "../engine/commands";
import { engineStore } from "../engine/engine-core";
import { applyAutoCutSilence, formatTime } from "../engine/silence-apply";
import {
	MODE_CONFIGS,
	analyzeClipSpeechIslands,
	buildCutPlan,
	buildPreviewRegions,
} from "../engine/silence-detection";
import { rethreshold } from "../engine/silence-rethreshold";
import type {
	CutPlan,
	PreviewRegion,
	SilenceAnalysisResult,
} from "../engine/silence-types";
import FadeCurve from "./fade-curve";
import InteractiveWaveform from "./interactive-waveform";

interface AutoCutSilencePanelProps {
	clipId: string;
	onClose: () => void;
}

// Slider range: -60 dB (very sensitive) to -10 dB (very aggressive)
const THRESHOLD_MIN = -60;
const THRESHOLD_MAX = -10;

export default function AutoCutSilencePanel({
	clipId,
	onClose,
}: AutoCutSilencePanelProps) {
	// â”€â”€ Threshold slider (dB) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const [thresholdDb, setThresholdDb] = useState(-38);

	// â”€â”€ Trim positions (ms, relative to audio start) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const [trimStartMs, setTrimStartMs] = useState(0);
	const [trimEndMs, setTrimEndMs] = useState(0);

	// â”€â”€ Fade settings (ms) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const [fadeInMs, setFadeInMs] = useState(0);
	const [fadeOutMs, setFadeOutMs] = useState(0);

	// â”€â”€ Analysis state â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const [isAnalyzing, setIsAnalyzing] = useState(false);
	const [progress, setProgress] = useState(0);
	const [statusText, setStatusText] = useState("");
	const [result, setResult] = useState<SilenceAnalysisResult | null>(null);
	const [previewRegions, setPreviewRegions] = useState<PreviewRegion[]>([]);
	const [error, setError] = useState<string | null>(null);
	const [peaks, setPeaks] = useState<Float32Array | null>(null);


	// Get clip from engine store
	const clip = useMemo(() => {
		const state = engineStore.getState();
		return state.clips[clipId];
	}, [clipId]);

	// â”€â”€ Audio duration (from clip display range) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const clipDurationMs = useMemo(() => {
		if (!clip?.display) return 0;
		return clip.display.to - clip.display.from;
	}, [clip]);

	// --- Native measurement + analysis (no browser decode) ---
	const runAnalysis = useCallback(async () => {
		setIsAnalyzing(true);
		setError(null);
		setProgress(0);
		setStatusText("Measuring audio natively...");
		setResult(null);
		setPreviewRegions([]);
		setPeaks(null);
		setThresholdDb(-38);
		setTrimStartMs(0);
		setTrimEndMs(0);
		setFadeInMs(0);
		setFadeOutMs(0);

		try {
			const measured = await measureClipSpeechWindows(
				{
					assetId: clip?.assetId,
					details: clip?.details as Record<string, unknown> | undefined,
				},
				clipDurationMs || 0,
			);
			setPeaks(measured.peaks);
			setProgress(60);
			setStatusText("Detecting speech islands...");
			const analysisResult = await analyzeClipSpeechIslands(
				clipId,
				"balanced",
				measured.windows,
				(p, s) => {
					setProgress(p);
					setStatusText(s);
				},
			);

			setResult(analysisResult);
			setPreviewRegions(
				buildPreviewRegions(
					analysisResult,
					clip?.display?.from,
					clip?.display?.to,
				),
			);
		} catch (err) {
			setError(err instanceof Error ? err.message : "Analysis failed.");
		} finally {
			setIsAnalyzing(false);
		}
	}, [
		clipId,
		clip?.assetId,
		clip?.details,
		clip?.display?.from,
		clip?.display?.to,
		clipDurationMs,
	]);

	useEffect(() => {
		// A re-show of the panel for the SAME clip should not re-measure; a
		// DIFFERENT clip must never inherit this panel's analysis (the cut
		// plan would be applied to the wrong audio).
		runAnalysis();
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [clipId]);

	// â”€â”€ Live re-threshold when slider changes â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	useEffect(() => {
		if (!result || !result.energyDb || !result.windowTimeMs) return;

		const config = { ...MODE_CONFIGS.balanced };
		const totalMs = result.totalDurationMs;

		const rethresholded = rethreshold({
			original: result,
			newThresholdDb: thresholdDb,
			config,
			totalMs,
		});

		const newResult: SilenceAnalysisResult = {
			...result,
			speechIslands: rethresholded.speechIslands,
			gapRegions: rethresholded.gapRegions,
			removableDurationMs: rethresholded.removableDurationMs,
			removablePercentage: rethresholded.removablePercentage,
			derivedThresholdDb: thresholdDb,
		};

		const newRegions = buildPreviewRegions(
			newResult,
			clip?.display?.from,
			clip?.display?.to,
		);

		setPreviewRegions((prev) =>
			newRegions.map((nr) => {
				const old = prev.find((r) => r.id === nr.id);
				return old?.excluded ? { ...nr, excluded: true } : nr;
			}),
		);
	}, [thresholdDb, result, clip?.display?.from, clip?.display?.to]);

	// â”€â”€ Apply trim positions to preview regions â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const trimmedRegions = useMemo(() => {
		if (!previewRegions.length) return previewRegions;

		const startMs = trimStartMs;
		const endMs = clipDurationMs > 0 ? clipDurationMs - trimEndMs : 0;

		return previewRegions
			.map((r) => {
				const clampedStart = Math.max(r.startMs, startMs);
				const clampedEnd = Math.min(r.endMs, endMs);

				if (clampedEnd <= clampedStart) {
					return { ...r, action: "keep" as const, excluded: true };
				}

				if (clampedStart !== r.startMs || clampedEnd !== r.endMs) {
					return {
						...r,
						startMs: clampedStart,
						endMs: clampedEnd,
					};
				}
				return r;
			})
			.filter((r) => r.endMs > r.startMs);
	}, [previewRegions, trimStartMs, trimEndMs, clipDurationMs]);

	// â”€â”€ Cut plan derived from trimmed preview state â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const cutPlan: CutPlan = useMemo(() => {
		if (!result) {
			return {
				regions: [],
				originalDurationMs: 0,
				finalDurationMs: 0,
				reductionPercentage: 0,
				cutCount: 0,
				largestCutMs: 0,
				smallestCutMs: 0,
			};
		}
		const clipDur = clip?.display
			? clip.display.to - clip.display.from
			: result.totalDurationMs;
		return buildCutPlan(trimmedRegions, clipDur);
	}, [trimmedRegions, result]);

	// â”€â”€ Toggle a region â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const toggleRegion = useCallback((id: string) => {
		setPreviewRegions((prev) =>
			prev.map((r) => (r.id === id ? { ...r, excluded: !r.excluded } : r)),
		);
	}, []);

	// â”€â”€ Threshold slider change â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const handleThresholdChange = useCallback((value: number) => {
		setThresholdDb(value);
	}, []);

	// â”€â”€ Apply cuts â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const handleApply = useCallback(async () => {
		if (!clip || !result) return;

		const removeRegions = cutPlan.regions
			.filter((r) => r.action === "remove" && !r.excluded)
			.sort((a, b) => a.startMs - b.startMs);

		for (const region of removeRegions) {
			engineStore.dispatch(setPlayhead(region.startMs));
			await new Promise((r) => setTimeout(r, 120));
		}

		// The cut is ONE user gesture: it must cost one undo entry on both
		// stacks and reach the native store as ONE ordered batch. The local
		// begin/end pair gives the browser build a single history entry; the
		// facade's batch dispatcher replays the same commands, in order,
		// inside a single native transaction.
		engineStore.beginBatch();
		try {
			await applyAutoCutSilence(
				{
					id: clip.id,
					display: clip.display,
					trim: clip.trim,
					trackId: clip.trackId,
					name: clip.name || "",
					type: clip.type,
					details: clip.details as Record<string, unknown>,
					linkGroupId: clip.linkGroupId,
				},
				cutPlan,
				engineStore,
			);
		} finally {
			engineStore.endBatch("Auto Cut Silence");
		}

		onClose();
	}, [clip, result, cutPlan, onClose]);

	// â”€â”€ Error states â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	if (!clip) {
		return (
			<Dialog open onOpenChange={onClose}>
				<DialogContent className="max-w-md bg-[#121216] border border-white/[0.08] text-zinc-100 p-6 rounded-xl">
					<div className="flex flex-col items-center justify-center py-6 text-center text-sm text-zinc-400 gap-2">
						<AlertCircle className="w-8 h-8 text-zinc-500" />
						<p>Clip not found.</p>
					</div>
				</DialogContent>
			</Dialog>
		);
	}

	if (
		clip.type === "text" ||
		clip.type === "image" ||
		clip.type === "caption"
	) {
		return (
			<Dialog open onOpenChange={onClose}>
				<DialogContent className="max-w-md bg-[#121216] border border-white/[0.08] text-zinc-100 p-6 rounded-xl">
					<div className="flex flex-col items-center justify-center py-6 text-center text-sm text-zinc-400 gap-2">
						<AlertCircle className="w-8 h-8 text-zinc-500" />
						<p>Auto Cut Silence only works on video and audio clips.</p>
					</div>
				</DialogContent>
			</Dialog>
		);
	}

	return (
		<Dialog open onOpenChange={onClose}>
			<DialogContent className="bg-[#121216] border border-white/[0.08] text-zinc-100 p-0 rounded-xl max-h-[90vh] w-full max-w-[min(960px,calc(100vw-3rem))] overflow-hidden flex flex-col">
				{/* â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
				   SECTION 1: Header
				   â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â• */}
				<DialogHeader className="px-6 pt-5 pb-3 border-b border-white/[0.05] shrink-0">
					<DialogTitle className="flex items-center gap-2.5 text-[20px] font-semibold text-[#EAEAEA]">
						<div className="flex items-center justify-center w-8 h-8 rounded-lg bg-[#A78BFA]/10">
							<Scissors className="w-4 h-4 text-[#A78BFA]" />
						</div>
						Auto Cut Silence
					</DialogTitle>
					<p className="text-[13px] text-[#9A9AA3] ml-[42px] -mt-1">
						Detect and remove silence while preserving natural pauses.
					</p>
				</DialogHeader>

				{/* Scrollable content */}
				<div className="flex-1 overflow-y-auto overflow-x-hidden px-6 py-4 space-y-4 min-h-0">
					{/* â”€â”€ Progress Bar â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */}
					{isAnalyzing && (
						<div className="space-y-2 bg-[#18181D] p-4 border border-white/[0.05] rounded-xl">
							<div className="flex justify-between text-xs text-[#9A9AA3]">
								<span>{statusText}</span>
								<span className="font-semibold text-[#A78BFA]">
									{progress}%
								</span>
							</div>
							<div className="w-full h-1.5 bg-white/[0.06] rounded-full overflow-hidden">
								<div
									className="h-full bg-[#A78BFA] transition-[width] duration-300 rounded-full"
									style={{ width: `${progress}%` }}
								/>
							</div>
						</div>
					)}

					{/* â”€â”€ Error â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */}
					{error && (
						<div className="flex items-start gap-2 bg-red-950/30 border border-red-900/50 text-red-400 p-3 rounded-xl text-xs">
							<AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
							<span>{error}</span>
						</div>
					)}

					{/* â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
					   SECTION 2: Summary Cards (no icons)
					   â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â• */}
					{result && !isAnalyzing && (
						<div className="grid grid-cols-4 gap-3">
							<div className="rounded-xl p-3 border bg-[#18181D] border-white/[0.05]">
								<div className="text-[11px] text-[#6F6F78] uppercase tracking-wider mb-1">
									Original
								</div>
								<div className="text-[18px] font-semibold text-[#EAEAEA]">
									{formatTime(cutPlan.originalDurationMs)}
								</div>
							</div>
							<div className="rounded-xl p-3 border bg-[#A78BFA]/[0.06] border-[#A78BFA]/15">
								<div className="text-[11px] text-[#6F6F78] uppercase tracking-wider mb-1">
									After Cut
								</div>
								<div className="text-[18px] font-semibold text-[#A78BFA]">
									{formatTime(cutPlan.finalDurationMs)}
								</div>
							</div>
							<div className="rounded-xl p-3 border bg-[#A78BFA]/[0.06] border-[#A78BFA]/15">
								<div className="text-[11px] text-[#6F6F78] uppercase tracking-wider mb-1">
									Reduction
								</div>
								<div className="text-[18px] font-semibold text-[#A78BFA]">
									{cutPlan.reductionPercentage.toFixed(0)}%
								</div>
							</div>
							<div className="rounded-xl p-3 border bg-[#18181D] border-white/[0.05]">
								<div className="text-[11px] text-[#6F6F78] uppercase tracking-wider mb-1">
									Cuts
								</div>
								<div className="text-[18px] font-semibold text-[#EAEAEA]">
									{cutPlan.cutCount}
								</div>
							</div>
						</div>
					)}

					{/* â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
					   SECTION 3: Threshold Slider
					   â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â• */}
					{result && !isAnalyzing && (
						<div className="space-y-2">
							<div className="flex items-center justify-between">
								<Label className="text-[13px] font-medium text-[#9A9AA3]">
									Silence Threshold
								</Label>
								<span className="text-[13px] text-[#A78BFA] font-mono font-semibold">
									{thresholdDb.toFixed(1)} dB
								</span>
							</div>
							<input
								type="range"
								min={THRESHOLD_MIN}
								max={THRESHOLD_MAX}
								step={0.5}
								value={thresholdDb}
								onChange={(e) => handleThresholdChange(Number(e.target.value))}
								className="w-full h-1.5 bg-white/[0.06] rounded-full appearance-none cursor-pointer
									[&::-webkit-slider-thumb]:appearance-none
									[&::-webkit-slider-thumb]:w-3.5
									[&::-webkit-slider-thumb]:h-3.5
									[&::-webkit-slider-thumb]:rounded-full
									[&::-webkit-slider-thumb]:bg-[#A78BFA]
									[&::-webkit-slider-thumb]:border-2
									[&::-webkit-slider-thumb]:border-[#1B1B22]
									[&::-webkit-slider-thumb]:shadow-[0_0_0_1px_rgba(167,139,250,0.35)]
									[&::-webkit-slider-thumb]:transition-shadow
									[&::-webkit-slider-thumb]:hover:shadow-[0_0_0_1px_rgba(167,139,250,0.6)]
									[&::-moz-range-thumb]:w-3.5
									[&::-moz-range-thumb]:h-3.5
									[&::-moz-range-thumb]:rounded-full
									[&::-moz-range-thumb]:bg-[#A78BFA]
									[&::-moz-range-thumb]:border-2
									[&::-moz-range-thumb]:border-[#1B1B22]"
							/>
							<div className="flex justify-between text-[11px] text-[#6F6F78] px-0.5">
								<span>Less Cuts</span>
								<span>More Cuts</span>
							</div>
						</div>
					)}

					{/* â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
					   SECTION 4: Interactive Waveform + Fade Controls
					   â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â• */}
					{result && !isAnalyzing && peaks && (
						<div className="space-y-3 min-w-0">
							<div className="flex items-center justify-between gap-2">
								<Label className="text-[13px] font-medium text-[#9A9AA3] shrink-0">
									Waveform
								</Label>
								<div className="flex items-center gap-3 text-[11px] shrink-0">
									<span className="flex items-center gap-1">
										<span className="w-2 h-2 rounded-sm bg-[rgba(74,222,128,0.6)]" />
										<span className="text-[#9A9AA3]">Keep</span>
									</span>
									<span className="flex items-center gap-1">
										<span className="w-2 h-2 rounded-sm bg-[rgba(239,68,68,0.6)]" />
										<span className="text-[#9A9AA3]">Remove</span>
									</span>
									<span className="flex items-center gap-1">
										<span className="w-2 h-2 rounded-sm bg-[rgba(167,139,250,0.5)]" />
										<span className="text-[#9A9AA3]">Transition</span>
									</span>
								</div>
							</div>

							<div className="rounded-xl overflow-hidden border border-white/[0.06] bg-[#0E0E12] w-full">
								<InteractiveWaveform
									peaks={peaks}
									regions={trimmedRegions}
									totalDurationMs={clipDurationMs}
									trimStartMs={trimStartMs}
									trimEndMs={trimEndMs}
									playheadMs={-1}
									isPlaying={false}
									fadeInMs={fadeInMs}
									fadeOutMs={fadeOutMs}
									onTrimChange={(start, end) => {
										setTrimStartMs(start);
										setTrimEndMs(end);
									}}
									onRegionToggle={toggleRegion}
								/>
							</div>

							{/* Fade controls â€” compact single row */}
							<p className="text-[11px] text-[#6F6F78]">
								Fades smooth transitions between joined segments
							</p>
							<div className="flex items-center gap-5">
								<div className="flex items-center gap-2">
									<FadeCurve fadeInMs={fadeInMs} fadeOutMs={0} />
									<div className="flex items-center gap-1.5">
										<span className="text-[11px] text-[#6F6F78]">In</span>
										<input
											type="range"
											min={0}
											max={500}
											step={10}
											value={fadeInMs}
											onChange={(e) => setFadeInMs(Number(e.target.value))}
											className="w-20 h-1 bg-white/[0.06] rounded-full appearance-none cursor-pointer
												[&::-webkit-slider-thumb]:appearance-none
												[&::-webkit-slider-thumb]:w-2.5
												[&::-webkit-slider-thumb]:h-2.5
												[&::-webkit-slider-thumb]:rounded-full
												[&::-webkit-slider-thumb]:bg-[#A78BFA]
												[&::-moz-range-thumb]:w-2.5
												[&::-moz-range-thumb]:h-2.5
												[&::-moz-range-thumb]:rounded-full
												[&::-moz-range-thumb]:bg-[#A78BFA]"
										/>
										<span className="text-[11px] text-[#9A9AA3] font-mono w-10 text-right">
											{fadeInMs}ms
										</span>
									</div>
								</div>

								<div className="flex items-center gap-2">
									<FadeCurve fadeInMs={0} fadeOutMs={fadeOutMs} />
									<div className="flex items-center gap-1.5">
										<span className="text-[11px] text-[#6F6F78]">Out</span>
										<input
											type="range"
											min={0}
											max={500}
											step={10}
											value={fadeOutMs}
											onChange={(e) => setFadeOutMs(Number(e.target.value))}
											className="w-20 h-1 bg-white/[0.06] rounded-full appearance-none cursor-pointer
												[&::-webkit-slider-thumb]:appearance-none
												[&::-webkit-slider-thumb]:w-2.5
												[&::-webkit-slider-thumb]:h-2.5
												[&::-webkit-slider-thumb]:rounded-full
												[&::-webkit-slider-thumb]:bg-[#A78BFA]
												[&::-moz-range-thumb]:w-2.5
												[&::-moz-range-thumb]:h-2.5
												[&::-moz-range-thumb]:rounded-full
												[&::-moz-range-thumb]:bg-[#A78BFA]"
										/>
										<span className="text-[11px] text-[#9A9AA3] font-mono w-10 text-right">
											{fadeOutMs}ms
										</span>
									</div>
								</div>
							</div>
						</div>
					)}

					{/* SECTION 5: Audio Preview (engine spliced monitor unavailable) */}
					{result && !isAnalyzing && (
						<div className="flex items-start gap-2 bg-[#18181D] border border-white/[0.05] text-[#9A9AA3] p-3 rounded-xl text-[11px]">
							<AlertCircle className="w-4 h-4 shrink-0 mt-0.5 text-[#A78BFA]" />
							<span>
								Edited-audio preview needs an engine-side spliced monitor, which
								the native audio engine does not expose. Apply the cuts and use
								timeline playback to hear the result.
							</span>
						</div>
					)}
				</div>

				{/* â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
				   Footer: Action Buttons
				   â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â• */}
				<div className="px-6 py-3 border-t border-white/[0.05] flex justify-between items-center gap-3 shrink-0">
					<div className="text-[11px] text-[#6F6F78] min-w-0 truncate">
						{result && !isAnalyzing && (
							<span>
								Threshold: {thresholdDb.toFixed(1)} dB
								{Math.abs(thresholdDb - result.derivedThresholdDb) > 0.5
									? ` (adapted from ${result.derivedThresholdDb.toFixed(1)})`
									: ""}
							</span>
						)}
					</div>
					<div className="flex gap-2">
						<Button
							variant="ghost"
							onClick={onClose}
							disabled={isAnalyzing}
							className="text-[#9A9AA3] hover:text-[#EAEAEA] hover:bg-white/[0.05]"
						>
							Cancel
						</Button>
						{!isAnalyzing && result && (
							<Button
								variant="ghost"
								onClick={runAnalysis}
								className="text-[#9A9AA3] hover:text-[#EAEAEA] hover:bg-white/[0.05]"
							>
								Reanalyze
							</Button>
						)}
						<Button
							onClick={handleApply}
							disabled={isAnalyzing || !result || cutPlan.cutCount === 0}
							className="bg-[#A78BFA] hover:bg-[#B9A3FF] text-[#1A1330] font-semibold flex gap-2 rounded-lg"
						>
							<Scissors className="w-4 h-4" />
							Apply {cutPlan.cutCount} Cut{cutPlan.cutCount !== 1 ? "s" : ""}
						</Button>
					</div>
				</div>
			</DialogContent>
		</Dialog>
	);
}
