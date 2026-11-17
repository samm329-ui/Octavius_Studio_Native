"use client";

/**
 * scene/display-mode-control.tsx — compact Fit / Fill / Actual-pixels
 * selector for the Program Monitor (transport strip VIEW zone).
 *
 * Pushes the SAME display mode the native presenter renders with (the
 * DOM zoom twin follows `use-zoom` — both are fed from `scene.tsx`).
 */

import React from "react";
import type { DisplayMode } from "../player/preview-geometry";

const MODES: ReadonlyArray<{ id: DisplayMode; label: string; title: string }> =
	[
		{
			id: "fit",
			label: "Fit",
			title: "Fit — scale the picture to fill the monitor (letterboxed)",
		},
		{
			id: "fill",
			label: "Fill",
			title: "Fill — cover the monitor, cropping the overflow (never stretches)",
		},
		{
			id: "actual",
			label: "1:1",
			title: "Actual pixels — one sequence pixel per physical pixel",
		},
	];

const DisplayModeControl: React.FC<{
	mode: DisplayMode;
	onChange: (next: DisplayMode) => void;
}> = ({ mode, onChange }) => {
	return (
		<div
			role="group"
			aria-label="Monitor display mode"
			style={{
				display: "flex",
				alignItems: "center",
				height: 30,
				borderRadius: 7,
				overflow: "hidden",
				background: "#15171D",
				border: "1px solid rgba(255,255,255,0.065)",
			}}
		>
			{MODES.map(({ id, label, title }) => {
				const active = mode === id;
				return (
					<button
						key={id}
						type="button"
						aria-pressed={active}
						title={title}
						onClick={() => onChange(id)}
						style={{
							height: 28,
							minWidth: 34,
							padding: "0 8px",
							fontSize: 11,
							fontWeight: 600,
							fontVariantNumeric: "tabular-nums",
							cursor: "pointer",
							border: "none",
							borderLeft:
								id === "fit" ? "none" : "1px solid rgba(255,255,255,0.06)",
							background: active ? "rgba(167,139,250,0.16)" : "transparent",
							color: active
								? "rgba(233,213,255,0.95)"
								: "rgba(255,255,255,0.55)",
							transition: "background 120ms ease, color 120ms ease",
						}}
					>
						{label}
					</button>
				);
			})}
		</div>
	);
};

export default DisplayModeControl;
