"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import { WordSelectorPanel } from "./part_02";
import { ChevronDown, ChevronRight } from "lucide-react";
import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { dispatchTextCommands } from "../../utils/native-text-properties";
import {
	resolveGalleryAnimation,
	computeFrameBasedStyle,
} from "../../../player/animated/css-keyframes";
import { ANIMATIONS } from "../../animation-gallery-panel";
import {
	buildAnimPreviewTextStyle,
	resolveAnimPreviewStrokeLayers,
	resolveAnimPreviewWords,
} from "../../utils/animation-preview-style";

export interface AnimationsSectionProps {
	clipId: string | null;
	/** TXT-001: every target clip — edits broadcast to the same set the
	 * sibling sections edit, not just the displayed (first) clip. */
	clipIds?: string[];
	clip: any;
}

export const AnimationsSection: React.FC<AnimationsSectionProps> = ({
	clipId,
	clipIds,
	clip,
}) => {
	const [isOpen, setIsOpen] = useState(true);

	const details = (clip?.details ?? {}) as Record<string, any>;
	const clipAnimations = details.animations as
		| { in?: { name?: string }; out?: { name?: string }; loop?: { name?: string } }
		| undefined;

	const activeAnimName = clipAnimations?.in?.name as string | undefined;

	const clipWords = useMemo(() => {
		const text = (details.text as string) ?? "";
		return text.length > 0 ? text.split(/\s+/).filter(Boolean) : [];
	}, [details.text]);

	const animatedWordIndices = useMemo(() => {
		const raw = details.animatedWordIndices;
		if (!Array.isArray(raw)) return [];
		return raw as number[];
	}, [details.animatedWordIndices]);

	const currentValues = useMemo(() => {
		const animDef = activeAnimName ? ANIMATIONS.find((a) => a.key === activeAnimName) : null;
		return {
			duration: details.animDurationMs ?? animDef?.defaultDurationMs ?? 250,
			stagger: details.perWordStaggerMs ?? animDef?.defaultStaggerMs ?? 40,
			impact: details.impactIntensity ?? 0.5,
			variable: details.motionVariability ?? 0.5,
		};
	}, [activeAnimName, details.animDurationMs, details.perWordStaggerMs, details.impactIntensity, details.motionVariability]);

	const targetIds = clipIds && clipIds.length > 0 ? clipIds : clipId ? [clipId] : [];

	const dispatchPatch = useCallback(
		(patch: Record<string, any>) => {
			void dispatchTextCommands(targetIds.map((clipId) => ({
				type: "EDIT_TEXT" as const,
				payload: { clipId, edit: { kind: "properties" as const, patch } },
			})));
		},
		// eslint-disable-next-line react-hooks/exhaustive-deps
		[targetIds.join(",")],
	);

	const dispatchEdit = useCallback(
		(property: string, value: any) => {
			let safeValue: any = value;
			if (typeof value === "number") {
				safeValue = Number.isFinite(value) ? value : 0;
			}
			dispatchPatch({ [property]: safeValue });
		},
		[dispatchPatch],
	);

	const handleApply = useCallback(
		(animKey: string) => {
			void dispatchTextCommands(targetIds.map((clipId) => ({
				type: "EDIT_TEXT" as const,
				payload: { clipId, edit: { kind: "animation" as const, animationId: animKey } },
			})));
		},
		[targetIds.join(",")],
	);

	const handleDurationChange = useCallback(
		(v: number) => dispatchEdit("animDurationMs", v),
		[dispatchEdit],
	);

	const handleStaggerChange = useCallback(
		(v: number) => dispatchEdit("perWordStaggerMs", v),
		[dispatchEdit],
	);

	const handleImpactChange = useCallback(
		(v: number) => dispatchEdit("impactIntensity", v),
		[dispatchEdit],
	);

	const handleVariableChange = useCallback(
		(v: number) => dispatchEdit("motionVariability", v),
		[dispatchEdit],
	);

	const handleWordSelectionChange = useCallback(
		(indices: number[]) => dispatchEdit("animatedWordIndices", indices),
		[dispatchEdit],
	);

	const handleClearAnimation = useCallback(() => {
		void dispatchTextCommands(targetIds.map((clipId) => ({
			type: "EDIT_TEXT" as const,
			payload: { clipId, edit: { kind: "animation" as const, animationId: null } },
		})));
	}, [targetIds.join(",")]);

	if (!clip || clip.type !== "text") {
		return null;
	}

	return (
		<div className="border-b border-border/30">
			<button
				type="button"
				onClick={() => setIsOpen(!isOpen)}
				className="flex items-center gap-1 w-full px-1.5 py-1 text-[10px] font-medium text-muted-foreground hover:text-white transition-colors cursor-pointer"
			>
				{isOpen ? (
					<ChevronDown className="w-2 h-2 shrink-0" />
				) : (
					<ChevronRight className="w-2 h-2 shrink-0" />
				)}
				<span className="truncate">Animation</span>
			</button>
			{isOpen && (
				<div className="p-1.5 flex flex-col gap-2">
					{/* None card */}
					<div
						className={`flex flex-col rounded-lg overflow-hidden border transition-[border-color,background-color,box-shadow] cursor-pointer ${
							activeAnimName === null || activeAnimName === undefined
								? "border-[rgba(139,120,214,0.85)] ring-1 ring-[rgba(139,120,214,0.35)]"
								: "border-dashed border-[rgba(255,255,255,0.12)] hover:border-[rgba(255,255,255,0.2)]"
						}`}
						style={{ background: "#1D1D23" }}
						onClick={handleClearAnimation}
					>
						<div
							className="w-full flex items-center justify-center"
							style={{ height: 84, background: "#0C0D0F" }}
						>
							<div className="text-[13px] text-muted-foreground/60 font-medium">None</div>
						</div>
						<div className="px-2 py-1.5 flex items-center justify-between" style={{ background: "#1D1D23" }}>
							<div>
								<p className="text-[10px] font-medium truncate">None</p>
								<p className="text-[8px] text-muted-foreground capitalize">No animation</p>
							</div>
						</div>
					</div>

					{ANIMATIONS.map((a) => (
						<TextAnimCard
							key={a.key}
							item={a}
							previewDetails={details}
							isActive={activeAnimName === a.key}
							clipDurationMs={activeAnimName === a.key ? currentValues.duration : a.defaultDurationMs}
							clipStaggerMs={activeAnimName === a.key ? currentValues.stagger : a.defaultStaggerMs}
							clipImpact={activeAnimName === a.key ? currentValues.impact : 0.5}
							clipVariable={activeAnimName === a.key ? currentValues.variable : 0.5}
							words={clipWords}
							animatedWordIndices={activeAnimName === a.key ? animatedWordIndices : []}
							onApply={() => handleApply(a.key)}
							onDurationChange={handleDurationChange}
							onStaggerChange={handleStaggerChange}
							onImpactChange={handleImpactChange}
							onVariableChange={handleVariableChange}
							onWordSelectionChange={handleWordSelectionChange}
						/>
					))}
				</div>
			)}
		</div>
	);
};

// ── Text Animation Card ─────────────────────────────────────────────
export const PREVIEW_WORDS = ["Your", "text", "here"];

export interface TextAnimCardProps {
	item: (typeof ANIMATIONS)[number];
	/** TXT-005: selected clip's details for a resolved-style preview. */
	previewDetails?: Record<string, unknown>;
	isActive: boolean;
	clipDurationMs: number;
	clipStaggerMs: number;
	clipImpact: number;
	clipVariable: number;
	words: string[];
	animatedWordIndices: number[];
	onApply: () => void;
	onDurationChange: (v: number) => void;
	onStaggerChange: (v: number) => void;
	onImpactChange: (v: number) => void;
	onVariableChange: (v: number) => void;
	onWordSelectionChange: (indices: number[]) => void;
}

export const TextAnimCard: React.FC<TextAnimCardProps> = ({
	item,
	previewDetails,
	isActive,
	clipDurationMs,
	clipStaggerMs,
	clipImpact,
	clipVariable,
	words,
	animatedWordIndices,
	onApply,
	onDurationChange,
	onStaggerChange,
	onImpactChange,
	onVariableChange,
	onWordSelectionChange,
}) => {
	const [expanded, setExpanded] = useState(false);
	const [playing, setPlaying] = useState(false);
	const rafRef = useRef<number>(0);
	const startRef = useRef<number>(0);
	const [wordStyles, setWordStyles] = useState<React.CSSProperties[]>([]);

	const dur = clipDurationMs;
	const stagger = clipStaggerMs;
	const resolved = resolveGalleryAnimation(item.key);
	const isReverse = item.direction === "reverse";
	// TXT-005: preview the clip's actual words with its resolved style.
	const previewWords = useMemo(
		() => resolveAnimPreviewWords(words),
		[words],
	);
	const previewTextStyle = useMemo(
		() => buildAnimPreviewTextStyle(previewDetails),
		[previewDetails],
	);
	// TXT-032D: nested stroke rings (widest-first copies) for multi-layer clips.
	const previewStrokeLayers = useMemo(
		() => resolveAnimPreviewStrokeLayers(previewDetails),
		[previewDetails],
	);

	const animate = useCallback((timestamp: number) => {
		if (!startRef.current) startRef.current = timestamp;
		const elapsed = timestamp - startRef.current;

		const styles = previewWords.map((_, i) => {
			const wordDelay = i * stagger;
			const wordElapsed = Math.max(0, elapsed - wordDelay);

			if (item.loop) {
				const progress = (wordElapsed % dur) / dur;
				return computeFrameBasedStyle(resolved ?? item.key, progress, false, clipImpact, clipVariable);
			}

			const progress = Math.min(1, wordElapsed / dur);
			return computeFrameBasedStyle(resolved ?? item.key, progress, isReverse, clipImpact, clipVariable);
		});

		setWordStyles(styles);

		const totalMs = previewWords.length * stagger + dur;
		if (!item.loop && elapsed >= totalMs + 300) {
			setPlaying(false);
			return;
		}
		rafRef.current = requestAnimationFrame(animate);
	}, [dur, stagger, resolved, item.key, item.loop, isReverse, clipImpact, clipVariable, previewWords]);

	useEffect(() => {
		if (!playing) {
			if (rafRef.current) cancelAnimationFrame(rafRef.current);
			return;
		}
		startRef.current = 0;
		rafRef.current = requestAnimationFrame(animate);
		return () => {
			if (rafRef.current) cancelAnimationFrame(rafRef.current);
		};
	}, [playing, animate]);

	useEffect(() => {
		const t = setTimeout(() => setPlaying(true), 100);
		return () => clearTimeout(t);
	}, []);

	useEffect(() => {
		if (!playing && !item.loop) {
			const t = setTimeout(() => setPlaying(true), 800);
			return () => clearTimeout(t);
		}
	}, [playing, item.loop]);

	useEffect(() => {
		setPlaying(false);
		const t = setTimeout(() => setPlaying(true), 50);
		return () => clearTimeout(t);
	}, [dur, stagger, clipImpact, clipVariable]);

	const handleCardClick = () => {
		if (!isActive) {
			onApply();
		}
		setExpanded((prev) => !prev);
	};

	return (
		<div
			className={`flex flex-col rounded-lg overflow-hidden border transition-[border-color,background-color,box-shadow] ${
				isActive
					? "border-[rgba(139,120,214,0.85)] ring-1 ring-[rgba(139,120,214,0.35)]"
					: "border-[rgba(255,255,255,0.06)] hover:border-[rgba(255,255,255,0.12)]"
			}`}
			style={{ background: "#1D1D23" }}
		>
			<div onClick={handleCardClick} className="cursor-pointer">
				<div
					className="w-full"
					style={{
						height: 84,
						display: "flex",
						alignItems: "center",
						justifyContent: "center",
						background: "#0C0D0F",
					}}
				>
					<div
						style={{
							display: "flex",
							gap: 6,
							flexWrap: "wrap",
							justifyContent: "center",
							...previewTextStyle,
						}}
					>
						{previewWords.map((w, i) =>
							previewStrokeLayers.length > 1 ? (
								<span
									key={i}
									style={{
										display: "inline-grid",
										padding: "2px 4px",
										willChange: "transform, opacity",
										...wordStyles[i],
									}}
								>
									{previewStrokeLayers.map((l, li) => (
										<span
											key={li}
											aria-hidden="true"
											style={{
												gridArea: "1 / 1",
												color: "transparent",
												WebkitTextStroke: `${l.width}px ${l.color}`,
												paintOrder: "stroke fill",
												pointerEvents: "none",
											}}
										>
											{w}
										</span>
									))}
									<span style={{ gridArea: "1 / 1", WebkitTextStroke: "0px transparent" }}>{w}</span>
								</span>
							) : (
								<span
									key={i}
									style={{
										display: "inline-block",
										padding: "2px 4px",
										willChange: "transform, opacity",
										...wordStyles[i],
									}}
								>
									{w}
								</span>
							),
						)}
					</div>
				</div>
				<div className="px-2 py-1.5 flex items-center justify-between" style={{ background: "#1D1D23" }}>
					<div>
						<p className="text-[10px] font-medium truncate">{item.label}</p>
						<p className="text-[8px] text-muted-foreground capitalize">{item.category}</p>
					</div>
					<svg
						className={`w-3 h-3 text-muted-foreground transition-transform ${expanded ? "rotate-180" : ""}`}
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						strokeWidth={2}
					>
						<path strokeLinecap="round" strokeLinejoin="round" d="M19 9l-7 7-7-7" />
					</svg>
				</div>
			</div>

			{expanded && isActive && (
				<div
					className="px-3 py-2.5 flex flex-col gap-3 border-t border-white/5"
					style={{ background: "#16161B" }}
				>
					<SliderRow label="Duration" value={Math.round(dur)} min={80} max={1500} step={10} unit="" onChange={onDurationChange} />
					{!item.loop && (
						<SliderRow label="Word Delay" value={Math.round(stagger)} min={0} max={200} step={5} unit="" onChange={onStaggerChange} />
					)}
					<SliderRow label="Impact" value={Math.round(clipImpact * 100)} min={0} max={100} step={1} unit="%" onChange={(v) => onImpactChange(v / 100)} />
					<SliderRow label="Motion" value={Math.round(clipVariable * 100)} min={0} max={100} step={1} unit="%" onChange={(v) => onVariableChange(v / 100)} />

					{words.length > 0 && (
						<WordSelectorPanel
							words={words}
							selectedIndices={animatedWordIndices}
							onSelectionChange={onWordSelectionChange}
						/>
					)}
				</div>
			)}
		</div>
	);
};

// ── Slider Row ──────────────────────────────────────────────────────
export const SliderRow: React.FC<{
	label: string;
	value: number;
	min: number;
	max: number;
	step?: number;
	unit: string;
	onChange: (v: number) => void;
}> = ({ label, value, min, max, step = 1, unit, onChange }) => {
	const pct = ((value - min) / (max - min)) * 100;
	return (
		<div className="flex flex-col gap-1">
			<div className="flex items-center justify-between">
				<span className="text-[9px] text-white/50">{label}</span>
				<span className="text-[9px] text-white/70 font-medium tabular-nums">
					{value}{unit}
				</span>
			</div>
			<div className="relative h-5 flex items-center group">
				<div className="absolute inset-x-0 h-1 rounded-full bg-white/10 overflow-hidden pointer-events-none">
					<div
						className="h-full rounded-full"
						style={{
							width: `${pct}%`,
							background: "linear-gradient(90deg, rgba(139,120,214,0.45), rgba(139,120,214,0.9))",
						}}
					/>
				</div>
				<input
					type="range"
					min={min}
					max={max}
					step={step}
					value={value}
					className="absolute inset-0 w-full h-full opacity-0 cursor-pointer z-10"
					onChange={(e) => onChange(Number(e.target.value))}
				/>
				<div
					className="absolute h-3.5 w-3.5 rounded-full border-2 border-[rgba(139,120,214,1)] bg-[#1D1D23] shadow transition-transform group-hover:scale-110 pointer-events-none flex items-center justify-center"
					style={{ left: `calc(${pct}% - 7px)` }}
				>
					<div className="h-1.5 w-1.5 rounded-full bg-[rgba(139,120,214,1)]" />
				</div>
			</div>
		</div>
	);
};

// ── Word Selector Panel ─────────────────────────────────────────────
export interface WordSelectorPanelProps {
	words: string[];
	selectedIndices: number[];
	onSelectionChange: (indices: number[]) => void;
}
