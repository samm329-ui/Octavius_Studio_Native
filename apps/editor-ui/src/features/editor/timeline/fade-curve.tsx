"use client";

/**
 * fade-curve.tsx — SVG visualization of fade in/out curves
 *
 * Shows a small graph of the fade shape so users instantly
 * understand what the fade will sound like.
 */

interface FadeCurveProps {
	fadeInMs: number;
	fadeOutMs: number;
	maxMs?: number;
}

export default function FadeCurve({
	fadeInMs,
	fadeOutMs,
	maxMs = 500,
}: FadeCurveProps) {
	const w = 80;
	const h = 28;
	const pad = 2;

	const hasFadeIn = fadeInMs > 0;
	const hasFadeOut = fadeOutMs > 0;

	// Build fade-in path (left side): quadratic ease-out ramp 0→1
	const fadeInPath = hasFadeIn
		? (() => {
				const duration = Math.min(fadeInMs, maxMs);
				const x = pad + (duration / maxMs) * (w / 2 - pad * 2);
				const midX = pad + (x - pad) * 0.6;
				return `M${pad},${h - pad} Q${midX},${h - pad} ${x},${pad}`;
			})()
		: "";

	// Build fade-out path (right side): quadratic ease-in ramp 1→0
	const fadeOutPath = hasFadeOut
		? (() => {
				const duration = Math.min(fadeOutMs, maxMs);
				const startX = w - pad - (duration / maxMs) * (w / 2 - pad * 2);
				const endX = w - pad;
				const midX = startX + (endX - startX) * 0.4;
				return `M${startX},${pad} Q${midX},${pad} ${endX},${h - pad}`;
			})()
		: "";

	// Fill areas under curves
	const fadeInFill = hasFadeIn
		? (() => {
				const duration = Math.min(fadeInMs, maxMs);
				const x = pad + (duration / maxMs) * (w / 2 - pad * 2);
				const midX = pad + (x - pad) * 0.6;
				return `M${pad},${h - pad} Q${midX},${h - pad} ${x},${pad} L${x},${h - pad} Z`;
			})()
		: "";

	const fadeOutFill = hasFadeOut
		? (() => {
				const duration = Math.min(fadeOutMs, maxMs);
				const startX = w - pad - (duration / maxMs) * (w / 2 - pad * 2);
				const endX = w - pad;
				const midX = startX + (endX - startX) * 0.4;
				return `M${startX},${pad} Q${midX},${pad} ${endX},${h - pad} L${startX},${h - pad} Z`;
			})()
		: "";

	return (
		<svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} className="shrink-0">
			{/* Fade-in */}
			{fadeInFill && <path d={fadeInFill} fill="rgba(197, 174, 255, 0.15)" />}
			{fadeInPath && (
				<path
					d={fadeInPath}
					fill="none"
					stroke="#C4B5FD"
					strokeWidth="1.5"
					strokeLinecap="round"
				/>
			)}

			{/* Fade-out */}
			{fadeOutFill && <path d={fadeOutFill} fill="rgba(197, 174, 255, 0.15)" />}
			{fadeOutPath && (
				<path
					d={fadeOutPath}
					fill="none"
					stroke="#C4B5FD"
					strokeWidth="1.5"
					strokeLinecap="round"
				/>
			)}

			{/* Baseline */}
			<line
				x1={pad}
				y1={h - pad}
				x2={w - pad}
				y2={h - pad}
				stroke="rgba(255,255,255,0.1)"
				strokeWidth="0.5"
			/>
		</svg>
	);
}
