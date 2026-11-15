"use client";

/**
 * interactive-waveform.tsx — Canvas-based waveform with region overlays,
 * trim handles, and playhead for the Auto Cut Silence modal.
 *
 * Renders audio amplitude as mirrored bars with colored region overlays.
 * Supports click-to-toggle regions, drag trim handles, and playhead animation.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { PreviewRegion } from "../engine/silence-types";

const HANDLE_WIDTH = 8;
const MIN_TRIM_MS = 100;

interface InteractiveWaveformProps {
	/** Amplitude envelope (0..1 per native analysis bucket). */
	peaks: Float32Array | null;
	regions: PreviewRegion[];
	totalDurationMs: number;
	trimStartMs: number;
	trimEndMs: number;
	playheadMs: number;
	isPlaying: boolean;
	fadeInMs: number;
	fadeOutMs: number;
	onTrimChange: (startMs: number, endMs: number) => void;
	onRegionToggle: (id: string) => void;
	onSeek?: (ms: number) => void;
}

export default function InteractiveWaveform({
	peaks,
	regions,
	totalDurationMs,
	trimStartMs,
	trimEndMs,
	playheadMs,
	isPlaying,
	fadeInMs,
	fadeOutMs,
	onTrimChange,
	onRegionToggle,
	onSeek,
}: InteractiveWaveformProps) {
	const canvasRef = useRef<HTMLCanvasElement>(null);
	const containerRef = useRef<HTMLDivElement>(null);
	const [canvasWidth, setCanvasWidth] = useState(0);
	const [dragging, setDragging] = useState<"trim-start" | "trim-end" | null>(
		null,
	);
	const [hoveredRegion, setHoveredRegion] = useState<string | null>(null);

	const canvasHeight = 160;

	// ── Resample the native amplitude envelope to one value per pixel ──
	const amplitudeData = useMemo(() => {
		if (!peaks || peaks.length === 0 || canvasWidth <= 0) {
			return new Float32Array(0);
		}
		const amps: Float32Array = new Float32Array(canvasWidth);
		for (let px = 0; px < canvasWidth; px++) {
			const start = Math.floor((px / canvasWidth) * peaks.length);
			const end = Math.max(
				start + 1,
				Math.min(peaks.length, Math.floor(((px + 1) / canvasWidth) * peaks.length)),
			);
			let peak = 0;
			for (let i = start; i < end; i++) {
				if (peaks[i] > peak) peak = peaks[i];
			}
			amps[px] = peak;
		}
		return amps;
	}, [peaks, canvasWidth]);

	// ── Measure container width ───────────────────────────────────────
	useEffect(() => {
		if (!containerRef.current) return;
		const observer = new ResizeObserver((entries) => {
			for (const entry of entries) {
				setCanvasWidth(Math.floor(entry.contentRect.width));
			}
		});
		observer.observe(containerRef.current);
		return () => observer.disconnect();
	}, []);

	// ── Convert ms → pixel position ───────────────────────────────────
	const msToX = useCallback(
		(ms: number) => {
			if (totalDurationMs <= 0) return 0;
			return (ms / totalDurationMs) * canvasWidth;
		},
		[totalDurationMs, canvasWidth],
	);

	// ── Convert pixel position → ms ───────────────────────────────────
	const xToMs = useCallback(
		(x: number) => {
			if (canvasWidth <= 0) return 0;
			return (x / canvasWidth) * totalDurationMs;
		},
		[canvasWidth, totalDurationMs],
	);

	// ── Draw canvas ───────────────────────────────────────────────────
	useEffect(() => {
		const canvas = canvasRef.current;
		if (!canvas || canvasWidth <= 0) return;

		const ctx = canvas.getContext("2d");
		if (!ctx) return;

		const dpr = window.devicePixelRatio || 1;
		canvas.width = canvasWidth * dpr;
		canvas.height = canvasHeight * dpr;
		ctx.scale(dpr, dpr);

		// Clear
		ctx.clearRect(0, 0, canvasWidth, canvasHeight);

		// Background
		ctx.fillStyle = "#0E0E12";
		ctx.fillRect(0, 0, canvasWidth, canvasHeight);

		const cy = canvasHeight / 2;
		const maxBarH = canvasHeight * 0.42;

		// ── Draw region overlays (behind waveform) ────────────────────
		for (const region of regions) {
			const x = msToX(region.startMs);
			const w = Math.max(1, msToX(region.endMs) - x);

			let fill: string;
			if (region.type === "speech") {
				fill = "rgba(74, 222, 128, 0.18)";
			} else if (region.excluded) {
				fill = "rgba(113, 113, 122, 0.12)";
			} else if (region.action === "remove") {
				fill = "rgba(239, 68, 68, 0.18)";
			} else {
				fill = "rgba(234, 179, 8, 0.15)";
			}

			ctx.fillStyle = fill;
			ctx.fillRect(x, 0, w, canvasHeight);

			// Top/bottom border for removed regions
			if (region.action === "remove" && !region.excluded) {
				ctx.fillStyle = "rgba(239, 68, 68, 0.4)";
				ctx.fillRect(x, 0, w, 1);
				ctx.fillRect(x, canvasHeight - 1, w, 1);
			}
		}

		// ── Draw waveform bars ────────────────────────────────────────
		if (amplitudeData.length > 0) {
			const barWidth = Math.max(1, canvasWidth / amplitudeData.length);

			for (let i = 0; i < amplitudeData.length; i++) {
				const amp = amplitudeData[i];
				const barH = Math.max(1, amp * maxBarH);
				const x = i * barWidth;

				// Determine bar color based on region
				const ms = xToMs(x);
				const region = regions.find((r) => ms >= r.startMs && ms < r.endMs);

				if (region) {
					if (region.type === "speech") {
						ctx.fillStyle = "rgba(74, 222, 128, 0.6)";
					} else if (region.excluded) {
						ctx.fillStyle = "rgba(160, 160, 170, 0.35)";
					} else if (region.action === "remove") {
						ctx.fillStyle = "rgba(239, 68, 68, 0.55)";
					} else {
						ctx.fillStyle = "rgba(234, 179, 8, 0.5)";
					}
				} else {
					ctx.fillStyle = "rgba(255, 255, 255, 0.45)";
				}

				// Mirror from center
				ctx.fillRect(x, cy - barH, barWidth * 0.8, barH);
				ctx.fillRect(x, cy, barWidth * 0.8, barH);
			}
		}

		// ── Center line ───────────────────────────────────────────────
		ctx.strokeStyle = "rgba(255, 255, 255, 0.08)";
		ctx.lineWidth = 0.5;
		ctx.beginPath();
		ctx.moveTo(0, cy);
		ctx.lineTo(canvasWidth, cy);
		ctx.stroke();

		// ── Fade visualization at junction points between segments ────
		if ((fadeInMs > 0 || fadeOutMs > 0) && canvasWidth > 0) {
			const keepRegions = regions
				.filter((r) => r.action === "keep" && !r.excluded)
				.sort((a, b) => a.startMs - b.startMs);

			for (let i = 0; i < keepRegions.length; i++) {
				const region = keepRegions[i];
				const regionStartX = msToX(region.startMs);
				const regionEndX = msToX(region.endMs);
				const isFirst = i === 0;
				const isLast = i === keepRegions.length - 1;

				// Fade-in at start (only for segments after the first)
				if (!isFirst && fadeInMs > 0) {
					const fadePixels = (fadeInMs / totalDurationMs) * canvasWidth;
					const fadeEndX = Math.min(regionStartX + fadePixels, regionEndX);

					ctx.strokeStyle = "rgba(197, 174, 255, 0.7)";
					ctx.lineWidth = 2;
					ctx.beginPath();
					ctx.moveTo(regionStartX, canvasHeight);
					ctx.lineTo(fadeEndX, 0);
					ctx.stroke();

					ctx.fillStyle = "rgba(197, 174, 255, 0.08)";
					ctx.beginPath();
					ctx.moveTo(regionStartX, canvasHeight);
					ctx.lineTo(fadeEndX, 0);
					ctx.lineTo(fadeEndX, canvasHeight);
					ctx.closePath();
					ctx.fill();
				}

				// Fade-out at end (only for segments before the last)
				if (!isLast && fadeOutMs > 0) {
					const fadePixels = (fadeOutMs / totalDurationMs) * canvasWidth;
					const fadeStartX = Math.max(regionEndX - fadePixels, regionStartX);

					ctx.strokeStyle = "rgba(197, 174, 255, 0.7)";
					ctx.lineWidth = 2;
					ctx.beginPath();
					ctx.moveTo(fadeStartX, 0);
					ctx.lineTo(regionEndX, canvasHeight);
					ctx.stroke();

					ctx.fillStyle = "rgba(197, 174, 255, 0.08)";
					ctx.beginPath();
					ctx.moveTo(fadeStartX, 0);
					ctx.lineTo(regionEndX, canvasHeight);
					ctx.lineTo(fadeStartX, canvasHeight);
					ctx.closePath();
					ctx.fill();
				}
			}
		}

		// ── Trim region dimming (areas outside trim) ──────────────────
		const trimStartX = msToX(trimStartMs);
		const trimEndX = msToX(totalDurationMs - trimEndMs);

		// Dim left of trim start
		if (trimStartX > 0) {
			ctx.fillStyle = "rgba(0, 0, 0, 0.5)";
			ctx.fillRect(0, 0, trimStartX, canvasHeight);
		}

		// Dim right of trim end
		if (trimEndX < canvasWidth) {
			ctx.fillStyle = "rgba(0, 0, 0, 0.5)";
			ctx.fillRect(trimEndX, 0, canvasWidth - trimEndX, canvasHeight);
		}

		// ── Playhead ──────────────────────────────────────────────────
		if (playheadMs >= 0) {
			const phX = msToX(playheadMs);
			ctx.strokeStyle = "#EF4444";
			ctx.lineWidth = 2;
			ctx.beginPath();
			ctx.moveTo(phX, 0);
			ctx.lineTo(phX, canvasHeight);
			ctx.stroke();

			// Playhead diamond
			ctx.fillStyle = "#EF4444";
			ctx.beginPath();
			ctx.moveTo(phX, 0);
			ctx.lineTo(phX - 4, -4);
			ctx.lineTo(phX + 4, -4);
			ctx.closePath();
			ctx.fill();
		}
	}, [
		amplitudeData,
		regions,
		totalDurationMs,
		trimStartMs,
		trimEndMs,
		playheadMs,
		fadeInMs,
		fadeOutMs,
		canvasWidth,
		canvasHeight,
		msToX,
		xToMs,
	]);

	// ── Mouse interaction handlers ────────────────────────────────────
	const getMsFromEvent = useCallback(
		(e: React.MouseEvent) => {
			const rect = containerRef.current?.getBoundingClientRect();
			if (!rect) return 0;
			const x = e.clientX - rect.left;
			return xToMs(x);
		},
		[xToMs],
	);

	const getRegionAtMs = useCallback(
		(ms: number) => {
			return regions.find((r) => ms >= r.startMs && ms < r.endMs);
		},
		[regions],
	);

	const handleMouseDown = useCallback(
		(e: React.MouseEvent) => {
			const rect = containerRef.current?.getBoundingClientRect();
			if (!rect) return;
			const x = e.clientX - rect.left;
			const ms = xToMs(x);

			// Check if near trim handle
			const trimStartX = msToX(trimStartMs);
			const trimEndX = msToX(totalDurationMs - trimEndMs);

			if (Math.abs(x - trimStartX) < HANDLE_WIDTH + 4) {
				setDragging("trim-start");
				e.preventDefault();
				return;
			}
			if (Math.abs(x - trimEndX) < HANDLE_WIDTH + 4) {
				setDragging("trim-end");
				e.preventDefault();
				return;
			}

			// Click on region → toggle
			const region = getRegionAtMs(ms);
			if (region && region.type !== "speech") {
				onRegionToggle(region.id);
				return;
			}

			// Click on waveform → seek
			if (onSeek) {
				onSeek(ms);
			}
		},
		[
			xToMs,
			msToX,
			trimStartMs,
			trimEndMs,
			totalDurationMs,
			getRegionAtMs,
			onRegionToggle,
			onSeek,
		],
	);

	const handleMouseMove = useCallback(
		(e: React.MouseEvent) => {
			const rect = containerRef.current?.getBoundingClientRect();
			if (!rect) return;
			const x = e.clientX - rect.left;
			const ms = xToMs(x);

			if (dragging === "trim-start") {
				const newStart = Math.max(
					0,
					Math.min(ms, totalDurationMs - trimEndMs - MIN_TRIM_MS),
				);
				onTrimChange(newStart, trimEndMs);
				return;
			}

			if (dragging === "trim-end") {
				const maxEnd = totalDurationMs - trimStartMs - MIN_TRIM_MS;
				const newTrimEnd = Math.max(0, Math.min(totalDurationMs - ms, maxEnd));
				onTrimChange(trimStartMs, newTrimEnd);
				return;
			}

			// Hover cursor
			const trimStartX = msToX(trimStartMs);
			const trimEndX = msToX(totalDurationMs - trimEndMs);
			const container = containerRef.current;

			if (container) {
				if (
					Math.abs(x - trimStartX) < HANDLE_WIDTH + 4 ||
					Math.abs(x - trimEndX) < HANDLE_WIDTH + 4
				) {
					container.style.cursor = "ew-resize";
				} else {
					const region = getRegionAtMs(ms);
					container.style.cursor =
						region && region.type !== "speech" ? "pointer" : "default";
				}
			}

			// Hovered region highlight
			const region = getRegionAtMs(ms);
			setHoveredRegion(region?.id ?? null);
		},
		[
			dragging,
			xToMs,
			msToX,
			trimStartMs,
			trimEndMs,
			totalDurationMs,
			onTrimChange,
			getRegionAtMs,
		],
	);

	const handleMouseUp = useCallback(() => {
		setDragging(null);
	}, []);

	// Global mouseup to end drag even if mouse leaves container
	useEffect(() => {
		if (!dragging) return;
		const up = () => setDragging(null);
		window.addEventListener("mouseup", up);
		return () => window.removeEventListener("mouseup", up);
	}, [dragging]);

	// ── Trim handle positions ─────────────────────────────────────────
	const trimStartX = msToX(trimStartMs);
	const trimEndX = msToX(totalDurationMs - trimEndMs);

	return (
		<div
			ref={containerRef}
			className="relative w-full select-none"
			style={{ height: canvasHeight }}
			onMouseDown={handleMouseDown}
			onMouseMove={handleMouseMove}
			onMouseUp={handleMouseUp}
			onMouseLeave={() => {
				setHoveredRegion(null);
				if (!dragging && containerRef.current) {
					containerRef.current.style.cursor = "default";
				}
			}}
		>
			{/* Canvas for waveform + regions */}
			<canvas
				ref={canvasRef}
				width={canvasWidth}
				height={canvasHeight}
				style={{ width: canvasWidth, height: canvasHeight }}
				className="absolute inset-0"
			/>

			{/* SVG overlay for trim handles + playhead labels */}
			<svg
				width={canvasWidth}
				height={canvasHeight}
				viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
				className="absolute inset-0 pointer-events-none"
			>
				{/* Trim start handle */}
				<rect
					x={trimStartX - HANDLE_WIDTH / 2}
					y={0}
					width={HANDLE_WIDTH}
					height={canvasHeight}
					fill="#C4B5FD"
					rx={2}
					opacity={0.9}
					className="pointer-events-auto cursor-ew-resize"
				/>
				{/* Handle grip lines */}
				<line
					x1={trimStartX - 1}
					y1={canvasHeight / 2 - 8}
					x2={trimStartX - 1}
					y2={canvasHeight / 2 + 8}
					stroke="rgba(0,0,0,0.4)"
					strokeWidth={1}
				/>
				<line
					x1={trimStartX + 1}
					y1={canvasHeight / 2 - 8}
					x2={trimStartX + 1}
					y2={canvasHeight / 2 + 8}
					stroke="rgba(0,0,0,0.4)"
					strokeWidth={1}
				/>

				{/* Trim end handle */}
				<rect
					x={trimEndX - HANDLE_WIDTH / 2}
					y={0}
					width={HANDLE_WIDTH}
					height={canvasHeight}
					fill="#C4B5FD"
					rx={2}
					opacity={0.9}
					className="pointer-events-auto cursor-ew-resize"
				/>
				<line
					x1={trimEndX - 1}
					y1={canvasHeight / 2 - 8}
					x2={trimEndX - 1}
					y2={canvasHeight / 2 + 8}
					stroke="rgba(0,0,0,0.4)"
					strokeWidth={1}
				/>
				<line
					x1={trimEndX + 1}
					y1={canvasHeight / 2 - 8}
					x2={trimEndX + 1}
					y2={canvasHeight / 2 + 8}
					stroke="rgba(0,0,0,0.4)"
					strokeWidth={1}
				/>

				{/* Trim start label */}
				{trimStartMs > 0 && (
					<text
						x={trimStartX + HANDLE_WIDTH / 2 + 4}
						y={canvasHeight - 6}
						fill="#C4B5FD"
						fontSize={10}
						fontFamily="monospace"
					>
						{formatMs(trimStartMs)}
					</text>
				)}

				{/* Trim end label */}
				{trimEndMs > 0 && (
					<text
						x={trimEndX - HANDLE_WIDTH / 2 - 4}
						y={canvasHeight - 6}
						fill="#C4B5FD"
						fontSize={10}
						fontFamily="monospace"
						textAnchor="end"
					>
						{formatMs(totalDurationMs - trimEndMs)}
					</text>
				)}
			</svg>
		</div>
	);
}

function formatMs(ms: number): string {
	const s = Math.floor(ms / 1000);
	const m = Math.floor(s / 60);
	const sec = s % 60;
	return `${m}:${sec.toString().padStart(2, "0")}`;
}
